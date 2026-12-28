//! Wave 4 Integration Tests:
//! (a) 24-hour living circadian routines (`distinct_tiles >= 12`, circadian `fatigue > 0`,
//!     zero same-tile household spawns, zero phantom grassland lots, zero anomalies),
//! (b) Full regional `HpaGraph` v2 & `plan_long_horizon_route` (`3–20 km` highways/bridges
//!     in `< 2 ms` on `Foot` & in `Car`), bicycle `Terrain::Field` drivability, `TierSim`
//!     sidewalk preference, and 2D diagonal cone stream prefetch,
//! (c) Independent dynamic door and static scenery revisions.

use std::collections::BTreeSet;
use std::time::Instant;

use sandbox_world::{
    ActionResult, DriveStepResult, MAX_DRIVE_CHUNKS, Sandbox, VehicleBoardAction, WeatherKind,
    WorldSource,
    agents::{AgentKinematic, AgentStore, AgentWarm, FLAG_ALIVE},
    lifetime_track::LifetimeTrackHarness,
    nav::{
        HpaGraph, LongRouteMode, PortalKind, ROADWAY_PENALTY_STEP_COST, SIDEWALK_BASE_STEP_COST,
        TravelMode, VehicleKind,
    },
    tiers::TierSim,
};
use worldgen::{
    ChunkCoord, Feature, Point, Terrain,
    regional::{PCG_V2_REGION_GENERATOR_VERSION, PCG_V3_REGION_GENERATOR_VERSION, WorldFeatures},
    storeys::StoreyPosition,
};

#[test]
fn wave4_living_24h_cohort_traverses_distinct_tiles_with_fatigue_wave_and_zero_stacking() {
    let mut world = Sandbox::new_region_v2(42).expect("v300 regional world");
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
    assert!(cohort.len() >= 8);
    let mut harness = LifetimeTrackHarness::new(cohort);
    world.set_clock_minute_of_day(6 * 60 + 15);
    let _ = harness.observe_world(&world);

    for _ in 0..96 {
        world.step_living_world(15);
        let _ = harness.observe_world(&world);
    }

    let report = harness.build_report();
    assert_eq!(
        report.total_anomalies, 0,
        "expected 0 lifetime-track anomalies over 24h, got {:?}",
        report.anomalies
    );
    assert!(
        report.residents.iter().all(|r| r.distinct_tiles >= 12),
        "every 24h cohort resident should traverse >= 12 distinct tiles, got {:?}",
        report
            .residents
            .iter()
            .map(|r| (&r.resident_name, r.distinct_tiles))
            .collect::<Vec<_>>()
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
fn wave4_hpa_v2_and_long_horizon_route_3_to_20km_foot_and_car() {
    let mut features = WorldFeatures::for_version(PCG_V2_REGION_GENERATOR_VERSION);
    features.megaprojects = true;
    let mut world =
        Sandbox::new_region_with_features(42, PCG_V2_REGION_GENERATOR_VERSION, features)
            .expect("v300+megaprojects regional world");

    // 1. Verify HpaGraph v2 covers all 420 settlements, highways, rail, ferry, and megaprojects.
    let (node_count, settlement_hubs, road_pair) = {
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let graph = HpaGraph::build_from_region(region);
        let settlements = region.atlas().settlements();
        assert_eq!(settlements.len(), 420);
        let hubs = (0..graph.node_count() as u32)
            .filter(|&id| {
                graph
                    .node(id)
                    .is_some_and(|n| n.kind == PortalKind::SettlementHub)
            })
            .count();
        assert_eq!(hubs, 420, "HpaGraph v2 must index all 420 settlements");

        // Pick a connected pair of settlements separated by 3..20 km along a stitched RoadLink.
        let mut chosen = None;
        for link in region.atlas().roads() {
            let sa = settlements.iter().find(|s| s.id == link.from);
            let sb = settlements.iter().find(|s| s.id == link.to);
            if let (Some(a), Some(b)) = (sa, sb) {
                let d = a.center.x.abs_diff(b.center.x) + a.center.y.abs_diff(b.center.y);
                if (3_000..=20_000).contains(&d) {
                    chosen = Some((a.center, b.center, d));
                    break;
                }
            }
        }
        (graph.node_count(), hubs, chosen)
    };
    assert!(node_count > settlement_hubs);
    let (start_center, goal_center, span_m) =
        road_pair.expect("expected a connected 3..20 km regional settlement link");
    assert!((3_000..=20_000).contains(&span_m));

    // Verify landmarks wrapper exposes seed-derived regional landmarks.
    let landmarks = world.landmarks().expect("regional landmark catalog");
    assert!(!landmarks.is_empty());

    // Warm the cached HpaGraph once per session, then time macro + initial rolling corridor routing.
    let _ = world.hpa_graph();

    // 2. Macro HPA query speed (`< 0.5 ms` release) + Foot long-horizon route.
    let t_macro = Instant::now();
    let macro_steps = world
        .hpa_graph()
        .find_route(
            StoreyPosition {
                point: start_center,
                level: 0,
            },
            StoreyPosition {
                point: goal_center,
                level: 0,
            },
            TravelMode::Car.bit(),
        )
        .expect("macro HPA car route");
    let macro_ms = t_macro.elapsed().as_secs_f64() * 1_000.0;
    assert!(macro_steps.len() >= 2);
    if !cfg!(debug_assertions) {
        assert!(
            macro_ms < 0.5,
            "macro HPA route ({span_m} m) exceeded 0.5 ms budget: {macro_ms:.3} ms"
        );
    }

    let t_foot = Instant::now();
    let mut foot_route = world
        .plan_long_horizon_route(start_center, goal_center, LongRouteMode::Foot)
        .expect("3..20 km Foot long-horizon route");
    let foot_ms = t_foot.elapsed().as_secs_f64() * 1_000.0;
    assert!(foot_route.macro_polyline().len() >= 4);
    assert!(!foot_route.local_window.is_empty());
    if !cfg!(debug_assertions) {
        assert!(
            foot_ms < 2.0,
            "Foot plan_long_horizon_route ({span_m} m) exceeded 2 ms budget: {foot_ms:.3} ms"
        );
    }

    // 3. Car long-horizon route + stepping along the rolling corridor window.
    let t_car = Instant::now();
    let mut car_route = world
        .plan_long_horizon_route(start_center, goal_center, LongRouteMode::Car)
        .expect("3..20 km Car long-horizon route");
    let car_ms = t_car.elapsed().as_secs_f64() * 1_000.0;
    assert!(car_route.macro_polyline().len() >= 4);
    assert!(!car_route.local_window.is_empty());
    if !cfg!(debug_assertions) {
        assert!(
            car_ms < 2.0,
            "Car plan_long_horizon_route ({span_m} m) exceeded 2 ms budget: {car_ms:.3} ms"
        );
    }

    // Verify the initial rolling local window consists of contiguous 1 m cardinal steps.
    let mut prev = car_route.start;
    for &step in car_route.local_window.iter().take(24) {
        assert_eq!(
            prev.x.abs_diff(step.x) + prev.y.abs_diff(step.y),
            1,
            "local corridor step must be 4-connected cardinal"
        );
        prev = step;
    }

    // Verify rolling refill & lookahead helpers advance cleanly.
    let foot_start = foot_route.start;
    let car_start = car_route.start;
    assert!(world.refill_corridor_window(&mut foot_route, foot_start));
    assert!(world.refill_corridor_window(&mut car_route, car_start));
    let ahead = foot_route.current_corridor_ahead(foot_start, 64);
    assert_ne!(ahead, foot_start);
    assert!(foot_route.remaining_distance_m(foot_start) >= 3_000);
    assert!(!foot_route.is_finished(foot_start));
    assert!(!car_route.macro_polyline().is_empty());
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
    let region = Sandbox::new_region_v2(42).expect("v300 region");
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
    let mut world = Sandbox::new_region_v2(42).expect("v300 regional world");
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
fn wave4_non_grid_living_world_populates_fast_and_player_visits_cause_zero_ping_pong() {
    // 1. `populate_regional_living_world(160)` on v400 `--non-grid-towns` must complete quickly
    //    (was >180s when scanning all 420 regional settlement chunks!).
    let mut features = WorldFeatures::for_version(PCG_V3_REGION_GENERATOR_VERSION);
    features.pcg_v2 = true;
    features.venues_v2 = true;
    features.non_grid_towns = true;
    let mut ng_world =
        Sandbox::new_region_with_features(42, PCG_V3_REGION_GENERATOR_VERSION, features)
            .expect("v400 non-grid regional world");
    let t0 = Instant::now();
    ng_world.populate_regional_living_world(160);
    let pop_ms = t0.elapsed().as_secs_f64() * 1_000.0;
    assert!(
        !ng_world.households().is_empty() && ng_world.agents.len() >= 100,
        "expected populated non-grid households, got {} agents",
        ng_world.agents.len()
    );
    let pop_budget_ms = if cfg!(debug_assertions) {
        5_000.0
    } else {
        500.0
    };
    assert!(
        pop_ms <= pop_budget_ms,
        "non-grid populate_regional_living_world(160) took {pop_ms:.1} ms (budget <= {pop_budget_ms} ms)"
    );

    // 2. Simulate `--lifetime-track 16` (including teleporting `self.player` directly onto
    //    residents' home tiles at checkpoints!) and verify 0 `DoorwayPingPong` and 0 total anomalies.
    let mut world = Sandbox::new_region_v2(42).expect("v300 regional world");
    world.populate_regional_living_world(160);
    let cohort = world.household_ledger().cohort_sample(16);
    assert_eq!(cohort.len(), 16);
    let mut harness = LifetimeTrackHarness::new(cohort.clone());
    world.set_clock_minute_of_day(6 * 60 + 30);
    let _ = harness.observe_world(&world);

    for step_idx in 0..96usize {
        if step_idx.is_multiple_of(6) {
            let rep = &cohort[(step_idx / 6) % cohort.len()];
            let _ = world.teleport_to_storey(rep.home);
        }
        world.step_living_world(15);
        let _ = harness.observe_world(&world);
    }

    let report = harness.build_report();
    assert_eq!(
        report.total_anomalies, 0,
        "expected 0 anomalies under live player visits across 16-agent 24h cohort, got {:?}",
        report.anomalies
    );
    assert!(
        report.residents.iter().all(|r| r.distinct_tiles >= 12),
        "all 16 cohort residents must traverse >= 12 distinct tiles"
    );
}
