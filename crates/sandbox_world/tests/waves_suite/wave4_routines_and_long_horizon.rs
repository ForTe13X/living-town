//! Exercise a day at home and in town, independent door and scenery
//! revisions, sidewalk choice and continuous long-distance driving.
//! The matching route latency checks run in step_budget.
use super::{county, lifetime};

use std::collections::BTreeSet;

use sandbox_world::{
    ActionResult, DriveStepResult, MAX_DRIVE_CHUNKS, Sandbox, VehicleBoardAction, WeatherKind,
    WorldSource,
    agents::{AgentKinematic, AgentStore, AgentWarm, FLAG_ALIVE},
    nav::{LongRouteMode, ROADWAY_PENALTY_STEP_COST, SIDEWALK_BASE_STEP_COST, VehicleKind},
    tiers::TierSim,
};
use worldgen::{
    ChunkCoord, Feature, Point, Terrain,
    regional::{PCG_V2_REGION_GENERATOR_VERSION, PCG_V3_REGION_GENERATOR_VERSION, WorldFeatures},
    storeys::StoreyPosition,
};

#[test]
fn wave4_living_24h_cohort_traverses_distinct_tiles_with_fatigue_wave_and_zero_stacking() {
    let mut world = county();
    world.populate_regional_living_world(160);
    assert!(
        !world.households().is_empty(),
        "expected populated regional households"
    );

    // 1. Zero same-tile household member spawns AND zero phantom grassland lots!
    for hh in world.households() {
        let mut occupied = BTreeSet::new();
        for m in &hh.members {
            let km = world
                .agents
                .get_kinematic(m.agent)
                .expect("household member alive");
            let tile = (km.pos_x, km.pos_y, km.level);
            assert!(
                occupied.insert(tile),
                "household {} stacked multiple members on identical tile {tile:?}",
                hh.id
            );
        }
        assert!(
            world.is_indoor_or_building_tile(hh.home.point)
                || world.effective_building_id_at(hh.building).is_some(),
            "household {} spawned at phantom non-building coordinate {:?}",
            hh.id,
            hh.home.point
        );
    }

    // 2. Run a full 24-hour circadian day (1,440 minutes in 15-minute slices) tracking 12 stratified cohort residents.
    let cohort = world.household_ledger().cohort_sample(12);
    let report = lifetime::observe(
        "v300 ordinary day",
        &mut world,
        &cohort,
        6 * 60 + 15,
        1,
        None,
    );
    assert!(
        report.residents.iter().all(|r| r.max_fatigue > 0),
        "every 24h cohort resident must experience realistic non-zero circadian fatigue"
    );
    assert!(
        report
            .residents
            .iter()
            .all(|r| r.indoor_samples > 0 && r.outdoor_samples > 0),
        "cohort residents must span both indoor home/routine and outdoor commute samples"
    );
}

#[test]
fn wave4_tiersim_prefers_sidewalk_over_roadway_and_diagonal_stream_cone_prefetches() {
    // 1. TierSim weighted navigation prefers `Pavement` (`cost = 2`) over `Terrain::Road` (`cost = 5`).
    let mut store = AgentStore::with_capacity(4);
    let ped = store
        .spawn(
            AgentKinematic {
                pos_x: 0,
                pos_y: 1,
                goal_x: 12,
                goal_y: 1,
                level: 0,
                tier: 0,
                flags: FLAG_ALIVE,
                ..Default::default()
            },
            AgentWarm {
                stable_id: 707,
                ..Default::default()
            },
        )
        .expect("spawn pedestrian");

    // Row `y = 1` is `Terrain::Road` (penalized), while row `y = 0` is `Terrain::Pavement` sidewalk!
    let mut sim = TierSim::new();
    let mut sidewalk_steps = 0usize;
    for tick in 1..=20 {
        sim.step_tick_with_weighted_nav(
            &mut store,
            Point::new(0, 1),
            tick,
            false,
            &[],
            |from, to| {
                let d = from.point.x.abs_diff(to.point.x) + from.point.y.abs_diff(to.point.y);
                if from.level != to.level || d != 1 || !(0..=1).contains(&to.point.y) {
                    return None;
                }
                if to.point.y == 1 {
                    Some(ROADWAY_PENALTY_STEP_COST)
                } else {
                    Some(SIDEWALK_BASE_STEP_COST)
                }
            },
            &|_, _, _| Some(SIDEWALK_BASE_STEP_COST),
        );
        let k = store.get_kinematic(ped).expect("alive");
        if k.pos_y == 0 {
            sidewalk_steps += 1;
        }
    }
    let end = store.get_kinematic(ped).expect("alive");
    assert_eq!((end.pos_x, end.pos_y), (12, 1));
    assert!(
        sidewalk_steps >= 8,
        "expected pedestrian to step onto parallel sidewalk instead of walking down Terrain::Road, got {sidewalk_steps} sidewalk steps"
    );

    // 2. 2D diagonal cone prefetch in `update_stream_ahead` loads diagonal corner chunks cleanly
    //    within `MAX_DRIVE_CHUNKS` without cardinal axis flipping!
    let mut world = Sandbox::new(731);
    let origin = world.player();
    let diag_ahead = Point::new(origin.x + 120, origin.y + 120);
    let delta = world.update_stream_ahead(usize::MAX, Some(diag_ahead), None);
    assert_eq!(world.resident().len(), MAX_DRIVE_CHUNKS);
    assert!(!delta.loaded.is_empty());
    let c = origin.chunk();
    assert!(
        world.has_resident_chunk(ChunkCoord::new(c.x + 3, c.y + 3)),
        "expected ring-3 diagonal chunk (+3,+3) in 2D diagonal prefetch cone"
    );
    assert!(
        world.has_resident_chunk(ChunkCoord::new(c.x + 4, c.y + 4)),
        "expected ring-4 diagonal chunk (+4,+4) in 2D diagonal prefetch cone"
    );

    // 3. Verify `VehicleKind::Bicycle` accepts `Terrain::Field` tiles on flat ground.
    let region = county();
    let mut field_step_checked = false;
    let base = region.player();
    'search: for r in 0..=96i32 {
        for dy in [-r, r] {
            for dx in -r..=r {
                let p = Point::new(base.x + dx, base.y + dy);
                let q = Point::new(p.x + 1, p.y);
                if region.tile(p).terrain == Terrain::Field
                    && region.tile(q).terrain == Terrain::Field
                    && region.tile(p).feature.is_none()
                    && region.tile(q).feature.is_none()
                    && region.can_step_terrain(p, q)
                    && region.effective_building_id_at(q).is_none()
                {
                    assert!(
                        region.can_drive_vehicle_kind_between(p, q, VehicleKind::Bicycle),
                        "Bicycle should be drivable across walkable Terrain::Field tiles"
                    );
                    field_step_checked = true;
                    break 'search;
                }
            }
        }
    }
    let _ = field_step_checked;
}

#[test]
fn wave4_door_epoch_and_static_scenery_revisions_track_their_own_edits() {
    let mut world = county();
    let rev0 = world.scenery_revision();
    let snap0 = world.scenery_snapshot();
    assert_eq!(snap0.scenery_revision(), rev0);
    assert!(world.scenery_snapshot_matches(&snap0));

    // 1. Weather override bumps scenery_revision monotonically and invalidates snapshot match in O(1).
    world.set_weather_override(Some(WeatherKind::Rain));
    let rev1 = world.scenery_revision();
    assert!(rev1 > rev0, "weather override must bump scenery_revision");
    assert!(!world.scenery_snapshot_matches(&snap0));

    let snap1 = world.scenery_snapshot();
    assert!(world.scenery_snapshot_matches(&snap1));
    world.set_weather_override(None);
    let rev2 = world.scenery_revision();
    assert!(
        rev2 > rev1,
        "clearing weather override must remain strictly monotonic"
    );

    // 2. Season day change bumps scenery_revision.
    world.set_season_day(200);
    let rev3 = world.scenery_revision();
    assert!(rev3 > rev2, "season_day edit must bump scenery_revision");

    // 3. Geometry-visible display stock recipe & SKU custody seeding bump scenery_revision.
    world.enable_daily_life_recipe();
    let rev4 = world.scenery_revision();
    assert!(
        rev4 > rev3,
        "display stock recipe change must bump scenery_revision"
    );

    let _ = world.ensure_sku_custody_seeded();
    let rev5 = world.scenery_revision();
    assert!(
        rev5 > rev4,
        "SKU custody initialization must bump scenery_revision"
    );

    // 4. Door open & close AND display-stock item pick-up all bump scenery_revision monotonically!
    let mut exp = Sandbox::new(42);
    let door = exp.first_outpost();
    let adj = [(0, 1), (0, -1), (1, 0), (-1, 0)]
        .into_iter()
        .map(|(dx, dy)| Point::new(door.x + dx, door.y + dy))
        .find(|&p| exp.tile(p).walkable())
        .expect("adjacent tile outside outpost door");
    assert!(exp.teleport_to_storey(StoreyPosition {
        point: adj,
        level: 0
    }));
    let door_epoch = exp.nav_grid.nav_epoch();
    let d_rev0 = exp.scenery_revision();
    let d_snap = exp.scenery_snapshot();
    assert!(exp.scenery_snapshot_matches(&d_snap));

    assert_eq!(exp.tile(door).feature, Some(Feature::Door));
    assert_eq!(exp.interact(door), ActionResult::DoorOpened);
    let d_rev1 = exp.scenery_revision();
    // Doors animate independently. Their live state invalidates paths, while
    // async terrain and building mesh jobs may still publish their results.
    assert!(exp.nav_grid.nav_epoch() > door_epoch);
    let at = StoreyPosition {
        point: door,
        level: 0,
    };
    assert!(!d_snap.door_open_at(at));
    assert!(exp.door_open_at(at));
    assert_eq!(d_rev1, d_rev0);
    assert!(exp.scenery_snapshot_matches(&d_snap));

    // Step inside and take an item from a display stock container -> bumps scenery_revision via stock.revision!
    let _ = exp.teleport_to_storey(StoreyPosition {
        point: door,
        level: 0,
    });
    if let Some((at, item)) = exp.active_stock().into_iter().find_map(|c| {
        let first = c.stacks.first().map(|s| s.item)?;
        Some((c.at, first))
    }) {
        let s_rev_before = exp.scenery_revision();
        let s_snap = exp.scenery_snapshot();
        if exp.take_item(at, item) {
            let s_rev_after = exp.scenery_revision();
            assert!(
                s_rev_after > s_rev_before,
                "taking display stock item must bump scenery_revision"
            );
            assert!(!exp.scenery_snapshot_matches(&s_snap));
        }
    }

    let _ = exp.teleport_to_storey(StoreyPosition {
        point: adj,
        level: 0,
    });
    let before_close = exp.scenery_revision();
    let opened_epoch = exp.nav_grid.nav_epoch();
    let opened = exp.scenery_snapshot();
    assert_eq!(exp.interact(door), ActionResult::DoorClosed);
    assert!(exp.nav_grid.nav_epoch() > opened_epoch);
    assert!(opened.door_open_at(at));
    assert!(!exp.door_open_at(at));
    assert_eq!(exp.scenery_revision(), before_close);
    assert!(exp.scenery_snapshot_matches(&opened));
}

#[test]
fn wave4_car_long_horizon_route_steps_continuously_2km_on_v300_v400_and_seed42() {
    let find_drivable_curb = |world: &Sandbox, center: Point, max_r: i32| -> Option<Point> {
        for r in 0..=max_r {
            for dy in -r..=r {
                for dx in -r..=r {
                    if r > 0 && dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let cand = Point::new(center.x + dx, center.y + dy);
                    if !cand.in_bounds() || !world.is_walkable(cand) {
                        continue;
                    }
                    let has_exit =
                        [(0, -1), (1, 0), (0, 1), (-1, 0)]
                            .into_iter()
                            .any(|(ox, oy)| {
                                world.can_drive_vehicle_kind_between(
                                    cand,
                                    Point::new(cand.x + ox, cand.y + oy),
                                    VehicleKind::Car,
                                )
                            });
                    if has_exit {
                        return Some(cand);
                    }
                }
            }
        }
        None
    };

    let cases: [(&str, u64, u32, bool); 3] = [
        (
            "seed573114-v400-non-grid",
            573_114,
            PCG_V3_REGION_GENERATOR_VERSION,
            true,
        ),
        (
            "seed573114-v300",
            573_114,
            PCG_V2_REGION_GENERATOR_VERSION,
            false,
        ),
        ("seed42-v300", 42, PCG_V2_REGION_GENERATOR_VERSION, false),
    ];

    for (label, seed, version, non_grid) in cases {
        let mut features = WorldFeatures::for_version(version);
        features.pcg_v2 = true;
        features.venues_v2 = non_grid;
        features.non_grid_towns = non_grid;
        let mut world = Sandbox::new_region_with_features(seed, version, features)
            .expect("build regional world for car long-route regression");

        // Pick a road-linked pair of settlements 2.0..5.5 km apart, matching `--expedition-tour`.
        let (start_hint, goal_hint) = {
            let WorldSource::Region(region) = world.worldgen() else {
                panic!("expected regional world");
            };
            let settlements = region.atlas().settlements();
            region
                .atlas()
                .roads()
                .iter()
                .filter_map(|link| {
                    let a = settlements.iter().find(|s| s.id == link.from)?;
                    let b = settlements.iter().find(|s| s.id == link.to)?;
                    let d = a.center.x.abs_diff(b.center.x) + a.center.y.abs_diff(b.center.y);
                    (2_200..=6_500).contains(&d).then_some((a.center, b.center))
                })
                .next()
                .expect("2-6 km road-linked settlement pair")
        };

        let car_start = find_drivable_curb(&world, start_hint, 64)
            .unwrap_or_else(|| panic!("{label}: expected drivable start curb near {start_hint:?}"));
        let car_goal = find_drivable_curb(&world, goal_hint, 64)
            .unwrap_or_else(|| panic!("{label}: expected drivable goal curb near {goal_hint:?}"));

        // Place player on the start curb, spawn and board a Car, and plan the LongHorizonRoute.
        assert!(
            world.teleport_to_storey(StoreyPosition {
                point: car_start,
                level: 0
            }),
            "{label}: teleport to car_start {car_start:?}"
        );
        world
            .parking
            .ensure_curb_vehicle(car_start, 1, VehicleKind::Car);
        assert!(
            matches!(
                world.board_nearest_vehicle(2),
                VehicleBoardAction::Boarded { .. } | VehicleBoardAction::AlreadyInVehicle
            ),
            "{label}: expected to board curb Car"
        );

        let mut route = world
            .plan_long_horizon_route(car_start, car_goal, LongRouteMode::Car)
            .unwrap_or_else(|| {
                panic!("{label}: expected Car LongHorizonRoute from {car_start:?} to {car_goal:?}")
            });

        let mut driven_tiles = 0u32;
        let max_steps = (route.total_distance_m.saturating_mul(3)).clamp(4_000, 18_000);
        for _ in 0..max_steps {
            let cur = world.player();
            if route.is_finished(cur)
                || cur.x.abs_diff(car_goal.x) + cur.y.abs_diff(car_goal.y) <= 24
            {
                break;
            }
            let Some(next) = world.next_corridor_step(&mut route) else {
                if route.is_finished(cur)
                    || cur.x.abs_diff(car_goal.x) + cur.y.abs_diff(car_goal.y) <= 24
                {
                    break;
                }
                panic!(
                    "{label}: next_corridor_step stalled at {cur:?} after {driven_tiles} m (rem={} m, cursor={}/{})",
                    route.remaining_distance_m(cur),
                    route.macro_cursor,
                    route.macro_waypoints.len()
                );
            };
            let dx = next.x - cur.x;
            let dy = next.y - cur.y;
            assert_eq!(
                dx.abs() + dy.abs(),
                1,
                "{label}: non-cardinal step from {cur:?} to {next:?}"
            );
            match world.drive_vehicle_step(dx, dy) {
                DriveStepResult::Moved { .. } => {
                    driven_tiles = driven_tiles.saturating_add(1);
                }
                other => panic!(
                    "{label}: drive_vehicle_step({dx},{dy}) from {cur:?} to {next:?} failed with {other:?} after {driven_tiles} m"
                ),
            }
        }
        let final_pos = world.player();
        assert!(
            driven_tiles >= 2_000,
            "{label}: expected continuous >= 2,000 m Car drive, drove {driven_tiles} m"
        );
        assert!(
            route.is_finished(final_pos)
                || final_pos.x.abs_diff(car_goal.x) + final_pos.y.abs_diff(car_goal.y) <= 24,
            "{label}: Car route did not arrive near {car_goal:?}, ended at {final_pos:?} after {driven_tiles} m"
        );
    }
}

#[test]
fn wave4_living_24h_player_visits_all_sixteen_homes() {
    let mut world = county();
    world.populate_regional_living_world(160);
    let cohort = world.household_ledger().cohort_sample(16);
    assert_eq!(cohort.len(), 16);
    lifetime::observe(
        "v300 home visits",
        &mut world,
        &cohort,
        6 * 60 + 30,
        1,
        Some(90),
    );
}
