//! Keep the benchmarks separate from long simulations. Start each
//! clock after the previous check finishes and its own setup is complete.
use sandbox_world::{
    Sandbox, WorldSource,
    biomech_v12::{PhysicalImplementKind, Vec3f},
    nav::{LongRouteMode, PortalKind, TravelMode},
    zeroclip_v14::{
        CapsuleSdf, ImplementSwingCommand, PhysicalImplementRigState, PhysicalToolAndMeleeSolver,
        Vec3,
    },
};
use std::{sync::Mutex, time::Instant};
use worldgen::{
    regional::{PCG_V2_REGION_GENERATOR_VERSION, PCG_V3_REGION_GENERATOR_VERSION, WorldFeatures},
    storeys::StoreyPosition,
};

static MEASUREMENT: Mutex<()> = Mutex::new(());

#[test]
fn p10_implement_solver_stays_under_1_5us_per_step() {
    let _timer = MEASUREMENT.lock().unwrap_or_else(|e| e.into_inner());
    let solver = PhysicalToolAndMeleeSolver::DEFAULT;
    let mut bench_rig = PhysicalImplementRigState::new(
        PhysicalImplementKind::FellingAxe,
        Vec3::new(0.0, 0.0, 1.38),
        Vec3::new(0.0, 0.36, 1.24),
        Vec3::Z,
        Vec3::Y,
        1.0,
        1.0,
    );
    let bench_cmd = ImplementSwingCommand {
        desired_grip_pos: Vec3::new(0.0, 0.40, 1.20),
        target_dir: Vec3::new(0.0, 0.92, -0.39),
        target_edge_forward: Vec3::new(0.0, -0.39, -0.92),
    };
    let bench_obs = [CapsuleSdf {
        a: Vec3::new(0.0, 1.10, 0.10),
        b: Vec3::new(0.0, 1.10, 1.40),
        radius: 0.16,
    }];
    for _ in 0..64 {
        let _ =
            solver.step_single_implement(&mut bench_rig, bench_cmd, &bench_obs, 0.0, 1.0 / 60.0);
    }
    let iters = 4_000_usize;
    let t0 = std::time::Instant::now();
    for i in 0..iters {
        if i % 16 == 0 {
            bench_rig.swing.current_dir = Vec3f::Z;
            bench_rig.swing.omega_rad_s = Vec3f::ZERO;
            bench_rig.swing.stamina_01 = 1.0;
        }
        let _ =
            solver.step_single_implement(&mut bench_rig, bench_cmd, &bench_obs, 0.0, 1.0 / 60.0);
    }
    let us_per_step = (t0.elapsed().as_secs_f64() * 1_000_000.0) / (iters as f64);
    println!("P10_SOLVER_US_PER_STEP={us_per_step:.3}");
    assert!(
        us_per_step < 1.5,
        "PhysicalToolAndMeleeSolver exceeded 1.5 us/step budget: {us_per_step:.3} us/step"
    );
}

#[test]
fn wave4_non_grid_living_world_populates_within_budget() {
    let _timer = MEASUREMENT.lock().unwrap_or_else(|e| e.into_inner());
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
    eprintln!(
        "non-grid population took {pop_ms:.1} ms for {} residents",
        ng_world.agents.len()
    );
    assert!(
        pop_ms <= pop_budget_ms,
        "non-grid populate_regional_living_world(160) took {pop_ms:.1} ms (budget <= {pop_budget_ms} ms)"
    );
}

#[test]
fn wave4_hpa_v2_and_long_horizon_route_3_to_20km_foot_and_car() {
    let _timer = MEASUREMENT.lock().unwrap_or_else(|e| e.into_inner());
    let mut features = WorldFeatures::for_version(PCG_V2_REGION_GENERATOR_VERSION);
    features.megaprojects = true;
    let mut world =
        Sandbox::new_region_with_features(42, PCG_V2_REGION_GENERATOR_VERSION, features)
            .expect("v300+megaprojects regional world");

    // Inspect the same graph the live route planner is about to use.
    let source = world.shared_worldgen();
    let WorldSource::Region(region) = source.as_ref() else {
        panic!("expected regional world");
    };
    let graph = world.hpa_graph();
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
    assert!(graph.node_count() > hubs);

    let road_pair = region.atlas().roads().iter().find_map(|link| {
        let a = settlements.iter().find(|s| s.id == link.from)?.center;
        let b = settlements.iter().find(|s| s.id == link.to)?.center;
        let distance = a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
        (3_000..=20_000)
            .contains(&distance)
            .then_some((a, b, distance))
    });
    let (start_center, goal_center, span_m) =
        road_pair.expect("expected a connected 3..20 km regional settlement link");
    assert!((3_000..=20_000).contains(&span_m));

    // Verify landmarks wrapper exposes seed-derived regional landmarks.
    let landmarks = world.landmarks().expect("regional landmark catalog");
    assert!(!landmarks.is_empty());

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
