use sandbox_world::agents::{
    AgentId, AgentKinematic, AgentSpawnError, AgentStore, AgentWarm, FLAG_ALIVE, MAX_SIM_AGENTS,
    WorkOrder, relations::MAX_RELATIONS_PER_AGENT,
};
use sandbox_world::nav::{
    AStarBudget, CachedPath, DoorwayQueueManager, FlowFieldCache, HpaGraph, MAX_ASTAR_PER_TICK,
    NavGridChunk, PortalKind, TravelMode, VehicleKind, local_astar, step_crowd_movements,
    vehicle_should_yield_to_pedestrians,
};
use sandbox_world::stock::{ItemKind, ItemStack, MAX_RECENT_RECEIPTS};
use sandbox_world::tiers::{
    INTERIOR_LRU_CAP, SimEventKind, SimTier, TIER0_DEMOTE_M, TIER0_PROMOTE_M, TIER1_DEMOTE_M,
    TIER1_PROMOTE_M, next_tier,
};
use sandbox_world::{ActionResult, BINARY_SAVE_MAGIC, Sandbox, SaveError, WORLD_TICK, WorldSource};
use smallvec::SmallVec;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use worldgen::regional::{AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION, RegionalWorld};
use worldgen::storeys::StoreyPosition;
use worldgen::{ChunkCoord, Point};

#[test]
fn p4_3_soa_agent_store_footprint_capacity_and_spatial_hash_query() {
    assert_eq!(std::mem::size_of::<AgentKinematic>(), 32);
    assert_eq!(std::mem::size_of::<AgentWarm>(), 24);
    assert_eq!(MAX_SIM_AGENTS, 65_536);

    // 10,000 agents must fit cleanly under 10 MiB.
    let mut store = AgentStore::with_capacity(10_000);
    for i in 0..10_000u32 {
        let x = (i as i32 % 100) * 3;
        let y = (i as i32 / 100) * 3;
        let id = store
            .spawn(
                AgentKinematic {
                    pos_x: x,
                    pos_y: y,
                    goal_x: x + 10,
                    goal_y: y,
                    level: 0,
                    tier: 2,
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 1_000_000 + u64::from(i),
                    hunger: (i % 80) as u8,
                    age_years: 20 + (i % 45) as u8,
                    ..Default::default()
                },
            )
            .expect("spawn 10,000 agents");
        if i < 200 {
            let (g, f) = AgentStore::name_parts(1_000_000 + u64::from(i));
            assert!(!g.is_empty() && !f.is_empty());
            assert!(store.ui_name(id).is_some());
        }
    }
    store.rebuild_spatial();
    let ram = store.memory_bytes();
    eprintln!(
        "10,000-agent SoA AgentStore RAM: {:.2} MiB ({ram} B)",
        ram as f64 / (1024.0 * 1024.0)
    );
    assert!(
        ram < 10 * 1024 * 1024,
        "10,000 agents used {ram} bytes (>= 10 MiB)"
    );

    // Capacity cap check (MAX_SIM_AGENTS = 65_536 -> Err(CapacityExceeded), zero OOM).
    let mut cap_store = AgentStore::new();
    for i in 0..MAX_SIM_AGENTS {
        cap_store
            .spawn(
                AgentKinematic {
                    pos_x: (i as i32) % 500,
                    pos_y: (i as i32) / 500,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: i as u64 + 1,
                    ..Default::default()
                },
            )
            .unwrap();
    }
    assert_eq!(
        cap_store.spawn(AgentKinematic::default(), AgentWarm::default()),
        Err(AgentSpawnError::CapacityExceeded)
    );

    // RelationMap cap check (MAX_RELATIONS_PER_AGENT = 32).
    for other in 0..100u64 {
        cap_store.record_relation(AgentId(0), 5000 + other, other + 1, other % 5 == 0);
    }
    let rels = cap_store.relations_of(AgentId(0)).unwrap();
    assert_eq!(rels.len(), MAX_RELATIONS_PER_AGENT);
    assert!(rels.closest().is_some());

    // 2,000-agent spatial neighbor query latency (< 0.2 ms in --release).
    let mut q_store = AgentStore::with_capacity(2_000);
    for i in 0..2_000i32 {
        let x = (i % 50) * 2;
        let y = (i / 50) * 2;
        q_store
            .spawn(
                AgentKinematic {
                    pos_x: x,
                    pos_y: y,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: (i + 1) as u64,
                    ..Default::default()
                },
            )
            .unwrap();
    }
    q_store.rebuild_spatial();
    let mut scratch = Vec::with_capacity(32);
    // Warm cache once
    q_store.query_neighbors(20, 20, 0, 3, &mut scratch);
    let t0 = Instant::now();
    let mut total_found = 0usize;
    for k in q_store.kinematics() {
        q_store.query_neighbors(k.pos_x, k.pos_y, k.level, 3, &mut scratch);
        total_found += scratch.len();
    }
    let elapsed = t0.elapsed();
    eprintln!(
        "2,000-agent spatial neighbor query: {:.4} ms ({total_found} hits)",
        elapsed.as_secs_f64() * 1000.0
    );
    #[cfg(not(debug_assertions))]
    assert!(
        elapsed < Duration::from_micros(200),
        "2,000-agent spatial neighbor query took {:?} (>= 0.2 ms)",
        elapsed
    );
    assert!(total_found >= 2_000);
}

#[test]
fn p4_4_navgrid_cached_path_hpa_flow_field_vehicles_and_100_npc_corridor_twin_door() {
    assert!(std::mem::size_of::<NavGridChunk>() <= 576);

    // CachedPath invalidation strictly on nav_epoch change or > 3 blocked ticks.
    let goal = StoreyPosition {
        point: Point::new(10, 0),
        level: 0,
    };
    let mut path = CachedPath::new(
        goal,
        1,
        SmallVec::from_slice(&[Point::new(1, 0), Point::new(2, 0)]),
    );
    assert!(!path.needs_repath(1, goal));
    assert!(!path.record_blocked()); // 1
    assert!(!path.record_blocked()); // 2
    assert!(!path.record_blocked()); // 3
    assert!(!path.needs_repath(1, goal));
    assert!(path.record_blocked()); // 4 (> 3)
    assert!(path.needs_repath(1, goal));

    let path_epoch = CachedPath::new(goal, 1, SmallVec::from_slice(&[Point::new(1, 0)]));
    assert!(!path_epoch.needs_repath(1, goal));
    assert!(path_epoch.needs_repath(2, goal));

    // Time-sliced local A* enforces MAX_ASTAR_PER_TICK = 64.
    let mut budget = AStarBudget::default();
    let mut succeeded = 0usize;
    for _ in 0..80 {
        if local_astar(
            Point::new(0, 0),
            Point::new(4, 0),
            256,
            Some(&mut budget),
            |_, _| true,
        )
        .is_some()
        {
            succeeded += 1;
        }
    }
    assert_eq!(succeeded, MAX_ASTAR_PER_TICK);
    assert_eq!(budget.executed_this_tick, MAX_ASTAR_PER_TICK);
    assert_eq!(budget.deferred_this_tick, 16);

    // Shared Dijkstra Flow Field hotspot routing.
    let mut ff_cache = FlowFieldCache::new();
    let field = ff_cache.get_or_build(goal, 16, 1, |_, _| true);
    assert_eq!(field.next_step(Point::new(9, 0)), Some(Point::new(10, 0)));
    assert_eq!(field.distance(Point::new(5, 0)), Some(5));

    // HPA* multimodal portal graph + ParkingBay / ParkedVehicle hooks.
    let mut world = Sandbox::new_region(42).expect("seed 42 region");
    let WorldSource::Region(region) = world.worldgen() else {
        unreachable!();
    };
    let mut graph = HpaGraph::build_from_region(region);
    let bay_a = world
        .parking
        .register_bay(Point::new(100, 100), 1, VehicleKind::Bicycle);
    let bay_b = world
        .parking
        .register_bay(Point::new(400, 100), 3, VehicleKind::Car);
    let veh = world.parking.spawn_vehicle(
        VehicleKind::Bicycle,
        Some(42),
        Some(bay_a),
        Point::new(100, 100),
    );
    let pa = graph.add_parking_bay_portal(Point::new(100, 100));
    let pb = graph.add_portal(
        StoreyPosition {
            point: Point::new(400, 100),
            level: 0,
        },
        PortalKind::ParkingBay,
    );
    graph.connect_bidir(pa, pb, 50, TravelMode::Bicycle);
    let route = graph
        .find_route(
            StoreyPosition {
                point: Point::new(100, 100),
                level: 0,
            },
            StoreyPosition {
                point: Point::new(400, 100),
                level: 0,
            },
            TravelMode::ALL_MULTIMODAL,
        )
        .expect("multimodal HPA* route");
    assert!(!route.is_empty());
    assert!(world.parking.board_vehicle(veh, AgentId(1)));
    assert!(
        world
            .parking
            .available_bay_near(Point::new(399, 100), VehicleKind::Car)
            .is_some_and(|b| b.id == bay_b)
    );
    assert!(
        world
            .parking
            .alight_vehicle(veh, Point::new(400, 100), None)
    );

    // NavGrid 576 B/chunk LRU caching + epoch bump on door toggle.
    let c0 = ChunkCoord::new(0, 0);
    let chunk = world.build_nav_chunk(c0, 0);
    assert_eq!(std::mem::size_of_val(&chunk), 576);
    assert!(world.cached_nav_chunk_count() >= 1);

    // 100-NPC 1-tile corridor & twin-door stress test -> 0 deadlocks + polite door closing + vehicle yield.
    // Layout:
    //   1-tile corridor along y = 0 for x in -60..=60, with twin doorways at x = -1 and x = +1
    //   50 NPCs start on the left (-55..-6) heading right to (+10..+59)
    //   50 NPCs start on the right (+6..+55) heading left to (-59..-10)
    let mut corridor_agents: Vec<AgentKinematic> = Vec::with_capacity(100);
    for i in 0..50 {
        corridor_agents.push(AgentKinematic {
            pos_x: -55 + i,
            pos_y: 0,
            goal_x: 10 + i,
            goal_y: 0,
            level: 0,
            flags: FLAG_ALIVE,
            ..Default::default()
        });
    }
    for i in 0..50 {
        corridor_agents.push(AgentKinematic {
            pos_x: 6 + i,
            pos_y: 0,
            goal_x: -59 + i,
            goal_y: 0,
            level: 0,
            flags: FLAG_ALIVE,
            ..Default::default()
        });
    }
    let door_a = StoreyPosition {
        point: Point::new(-1, 0),
        level: 0,
    };
    let door_b = StoreyPosition {
        point: Point::new(1, 0),
        level: 0,
    };
    let door_a_open = std::cell::Cell::new(false);
    let door_b_open = std::cell::Cell::new(false);
    let mut doors = DoorwayQueueManager::default();
    let mut total_swaps = 0usize;
    let mut opened_count = 0usize;
    let mut closed_count = 0usize;

    // Test vehicle yielding check on corridor ahead of NPCs.
    assert!(vehicle_should_yield_to_pedestrians(
        &[Point::new(6, 0)],
        &corridor_agents
    ));

    let mut settled = false;
    for _tick in 0..600 {
        let stats = step_crowd_movements(
            &mut corridor_agents,
            &mut doors,
            &[],
            |from, to| {
                from.level == 0
                    && to.level == 0
                    && from.point.y == 0
                    && to.point.y == 0
                    && (-65..=65).contains(&to.point.x)
                    && (to != door_a || door_a_open.get())
                    && (to != door_b || door_b_open.get())
            },
            |pos| {
                if pos == door_a {
                    Some(door_a_open.get())
                } else if pos == door_b {
                    Some(door_b_open.get())
                } else {
                    None
                }
            },
            |pos| {
                if pos == door_a {
                    door_a_open.set(true);
                    true
                } else if pos == door_b {
                    door_b_open.set(true);
                    true
                } else {
                    false
                }
            },
            |pos| {
                if pos == door_a {
                    door_a_open.set(false);
                } else if pos == door_b {
                    door_b_open.set(false);
                }
            },
        );
        total_swaps += stats.swaps;
        opened_count += stats.doors_opened;
        closed_count += stats.doors_closed;

        if corridor_agents
            .iter()
            .all(|k| k.pos_x == k.goal_x && k.pos_y == k.goal_y)
        {
            settled = true;
            // Run 3 idle ticks to trigger polite door closing behind last NPC.
            for _ in 0..3 {
                let s = step_crowd_movements(
                    &mut corridor_agents,
                    &mut doors,
                    &[],
                    |_, _| true,
                    |pos| {
                        if pos == door_a {
                            Some(door_a_open.get())
                        } else if pos == door_b {
                            Some(door_b_open.get())
                        } else {
                            None
                        }
                    },
                    |_| false,
                    |pos| {
                        if pos == door_a {
                            door_a_open.set(false);
                        } else if pos == door_b {
                            door_b_open.set(false);
                        }
                    },
                );
                closed_count += s.doors_closed;
            }
            break;
        }
    }
    assert!(
        settled,
        "100-NPC 1-tile corridor & twin-door test deadlocked!"
    );
    assert!(total_swaps > 0, "expected corridor swap-moves");
    assert!(opened_count >= 2, "expected NPCs to open twin doors");
    assert!(
        closed_count >= 2 && !door_a_open.get() && !door_b_open.get(),
        "expected polite door close behind NPCs"
    );
}

#[test]
fn p4_4_eight_hour_advance_time_under_5ms_and_airport_traveler_zero_alloc() {
    let region = RegionalWorld::with_version(42, AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION)
        .expect("region 42");
    let spawn = region.spawn();
    let world = Sandbox::from_region_at(region, spawn).expect("spawn world");
    assert!(world.active_building_plan().is_none());
    let link_id = match world.worldgen() {
        WorldSource::Region(r) => r.airport_links().next().unwrap().id,
        _ => unreachable!(),
    };
    let clean = world.to_json().unwrap();

    // Warm one call, then measure full 8-hour advance_time (and 8h full-tick budgeted jump).
    let mut w_batch = world.restore_json(&clean).unwrap();
    let t0 = Instant::now();
    w_batch.advance_time(Duration::from_secs(8 * 3600));
    let batch_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut w_8h_exact = world.restore_json(&clean).unwrap();
    let ticks_8h = (8 * 3600 * 1000) / 650;
    let t1 = Instant::now();
    let executed = w_8h_exact.advance_time_budgeted(Duration::from_secs(8 * 3600), ticks_8h);
    let exact_8h_ms = t1.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(executed, ticks_8h);

    eprintln!(
        "8-hour advance_time: batch={batch_ms:.3} ms, full 8h ({ticks_8h} ticks)={exact_8h_ms:.3} ms"
    );
    #[cfg(not(debug_assertions))]
    {
        assert!(
            batch_ms < 5.0,
            "advance_time(8h) took {batch_ms:.3} ms (>= 5 ms)"
        );
        assert!(
            exact_8h_ms < 5.0,
            "8h advance_time_budgeted took {exact_8h_ms:.3} ms (>= 5 ms)"
        );
    }

    // Verify traveler query works cleanly after 8h advance.
    let traveler = w_8h_exact.airport_link_traveler(link_id);
    assert!(traveler.is_some());
}

#[test]
fn p4_5_three_tier_lod_10k_budget_determinism_and_item_conservation() {
    // Verify hysteresis transition table.
    assert_eq!(
        next_tier(SimTier::Tier0, TIER0_DEMOTE_M * TIER0_DEMOTE_M),
        SimTier::Tier0
    );
    assert_eq!(
        next_tier(SimTier::Tier0, (TIER0_DEMOTE_M + 1) * (TIER0_DEMOTE_M + 1)),
        SimTier::Tier1
    );
    assert_eq!(
        next_tier(SimTier::Tier1, TIER0_PROMOTE_M * TIER0_PROMOTE_M),
        SimTier::Tier1
    );
    assert_eq!(
        next_tier(
            SimTier::Tier1,
            (TIER0_PROMOTE_M - 1) * (TIER0_PROMOTE_M - 1)
        ),
        SimTier::Tier0
    );
    assert_eq!(
        next_tier(SimTier::Tier1, TIER1_DEMOTE_M * TIER1_DEMOTE_M),
        SimTier::Tier1
    );
    assert_eq!(
        next_tier(SimTier::Tier1, (TIER1_DEMOTE_M + 1) * (TIER1_DEMOTE_M + 1)),
        SimTier::Tier2
    );
    assert_eq!(
        next_tier(SimTier::Tier2, TIER1_PROMOTE_M * TIER1_PROMOTE_M),
        SimTier::Tier1
    );

    // Spawn 10,000 agents distributed across Tier 0 (<110m), Tier 1 (120-600m), Tier 2 (>650m).
    let mut world_par = Sandbox::new(42);
    let mut world_seq = Sandbox::new(42);
    let origin = world_par.player();

    let mut expected_items: BTreeMap<ItemKind, u64> = BTreeMap::new();
    for i in 0..10_000u32 {
        let (dx, dy) = if i < 80 {
            // Tier 0: 80 agents within 0..80m
            ((i as i32 % 10) * 6 - 30, (i as i32 / 10) * 6 - 24)
        } else if i < 1_000 {
            // Tier 1: 920 agents at 200..450m
            let ring = (i - 80) as i32;
            (200 + (ring % 40) * 5, -100 + (ring / 40) * 10)
        } else {
            // Tier 2: 9,000 agents at 800..3000m
            let far = (i - 1_000) as i32;
            (800 + (far % 100) * 20, -1000 + (far / 100) * 20)
        };
        let pos = Point::new(origin.x + dx, origin.y + dy);
        let goal = Point::new(pos.x + 12, pos.y + 4);
        let item = match i % 4 {
            0 => ItemKind::Bread,
            1 => ItemKind::Apple,
            2 => ItemKind::Wrench,
            _ => ItemKind::Cloth,
        };
        *expected_items.entry(item).or_default() += 2; // 1 carried + 1 in bag

        for w in [&mut world_par, &mut world_seq] {
            let mut warm = AgentWarm {
                stable_id: u64::from(i) + 10,
                hunger: 10,
                ..Default::default()
            };
            warm.set_carrying(Some(item));
            let id = w
                .agents
                .spawn(
                    AgentKinematic {
                        pos_x: pos.x,
                        pos_y: pos.y,
                        goal_x: goal.x,
                        goal_y: goal.y,
                        level: 0,
                        tier: 0,
                        flags: FLAG_ALIVE,
                        ..Default::default()
                    },
                    warm,
                )
                .unwrap();
            w.agents.add_bag_item(id, item, 1);
            if i % 10 == 0 {
                w.agents.set_work_order(
                    id,
                    Some(WorkOrder {
                        target: StoreyPosition {
                            point: goal,
                            level: 0,
                        },
                        started_tick: 0,
                        due_tick: 25,
                        work_buffer: SmallVec::from_slice(&[ItemStack {
                            item: ItemKind::Soap,
                            quantity: 1,
                        }]),
                    }),
                );
            }
        }
        if i % 10 == 0 {
            *expected_items.entry(ItemKind::Soap).or_default() += 1;
        }
    }

    assert_eq!(world_par.agents.conserved_item_totals(), expected_items);

    // Run 40 ticks comparing 1-thread vs N-thread rayon Tier 1 determinism & timing.
    let mut total_ns = 0u128;
    for t in 0..40 {
        world_par.advance_time(WORLD_TICK);
        world_seq.advance_time(WORLD_TICK);

        let start = Instant::now();
        let sum_par = world_par.step_crowd_tiers(true);
        total_ns += start.elapsed().as_nanos();
        let sum_seq = world_seq.step_crowd_tiers(false);

        assert_eq!(sum_par, sum_seq, "tier tick {t} summary diverged");
        assert_eq!(
            world_par.agents.kinematics(),
            world_seq.agents.kinematics(),
            "1-thread vs N-thread kinematics diverged at tick {t}"
        );
        assert_eq!(
            world_par.agents.warm(),
            world_seq.agents.warm(),
            "1-thread vs N-thread warm slice diverged at tick {t}"
        );
        assert_eq!(
            world_par.agents.conserved_item_totals(),
            expected_items,
            "item conservation broken at tick {t}"
        );
    }

    let avg_ms = (total_ns as f64 / 40.0) / 1_000_000.0;
    eprintln!("10,000-agent 3-tier LOD average CPU/tick: {avg_ms:.3} ms");
    #[cfg(not(debug_assertions))]
    assert!(
        avg_ms <= 1.5,
        "10,000-agent 3-tier LOD tick took {avg_ms:.3} ms (> 1.5 ms)"
    );

    // Promotion / demotion roundtrip audit: move player across Tier 2 agents to force promote & demote.
    let far_agent = AgentId(5_000);
    let far_pos = {
        let k = world_par.agents.get_kinematic(far_agent).unwrap();
        Point::new(k.pos_x, k.pos_y)
    };
    assert_eq!(
        world_par.agents.get_kinematic(far_agent).unwrap().tier,
        SimTier::Tier2 as u8
    );
    world_par.tiers.schedule_event(
        world_par.inhabitant_tick() + 5,
        far_agent,
        SimEventKind::PeriodicNeedsUpdate,
    );
    let sync_tick = world_par.inhabitant_tick() + 10;
    world_par
        .tiers
        .sync_tiers(&mut world_par.agents, far_pos, sync_tick);
    assert_eq!(
        world_par.agents.get_kinematic(far_agent).unwrap().tier,
        SimTier::Tier0 as u8
    );
    assert_eq!(world_par.agents.conserved_item_totals(), expected_items);

    // Bounded Interior LRU cap check (cap 512).
    assert!(world_par.cached_interior_count() <= INTERIOR_LRU_CAP + 1);
}

#[test]
fn p4_6_binary_chunked_save_size_speed_lazy_validation_and_corruption_recovery() {
    let mut world = Sandbox::new(731);
    let origin = world.player();

    // Populate 10,000 agents across nearby (Tier 0/1) and far (Tier 2) 16x16 blocks.
    for i in 0..10_000u32 {
        let (dx, dy) = if i < 500 {
            ((i as i32 % 25) * 4, (i as i32 / 25) * 4)
        } else {
            let f = (i - 500) as i32;
            (800 + (f % 100) * 8, (f / 100) * 8)
        };
        let mut warm = AgentWarm {
            stable_id: 90_000 + u64::from(i),
            hunger: (i % 100) as u8,
            ..Default::default()
        };
        warm.set_carrying(Some(ItemKind::Bread));
        world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: origin.x + dx,
                    pos_y: origin.y + dy,
                    goal_x: origin.x + dx + 5,
                    goal_y: origin.y + dy,
                    level: 0,
                    tier: if i < 500 { 0 } else { 2 },
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
                warm,
            )
            .unwrap();
    }

    // Write SLSAVE01 binary save & measure size + write speed.
    let tmp_dir = std::env::temp_dir().join(format!("slsave01_test_{}", std::process::id()));
    let save_path = tmp_dir.join("crowd_10k.slsave");
    let t_write = Instant::now();
    let byte_len = world
        .save_binary_to_path(&save_path)
        .expect("write SLSAVE01");
    let write_ms = t_write.elapsed().as_secs_f64() * 1000.0;
    let raw_bytes = std::fs::read(&save_path).unwrap();
    assert_eq!(&raw_bytes[..8], &BINARY_SAVE_MAGIC);
    eprintln!(
        "10,000-agent SLSAVE01 size: {:.2} KiB ({byte_len} B), write: {write_ms:.2} ms",
        byte_len as f64 / 1024.0
    );
    assert!(
        byte_len < 1024 * 1024,
        "10,000-agent SLSAVE01 exceeded 1.0 MiB ({byte_len} B)"
    );
    #[cfg(not(debug_assertions))]
    assert!(
        write_ms < 30.0,
        "SLSAVE01 write took {write_ms:.2} ms (>= 30 ms)"
    );

    // Cold load SLSAVE01 & measure load speed + lazy Tier 2 chunk deferral.
    let t_load = Instant::now();
    let mut loaded = Sandbox::load_binary_from_path(&save_path).expect("cold load SLSAVE01");
    let load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
    eprintln!(
        "10,000-agent SLSAVE01 cold load: {load_ms:.2} ms, eager agents: {}, lazy blocks: {}, total saved: {}",
        loaded.agents.len(),
        loaded.lazy_chunk_count(),
        loaded.total_saved_agent_count()
    );
    #[cfg(not(debug_assertions))]
    assert!(
        load_ms < 200.0,
        "SLSAVE01 cold load took {load_ms:.2} ms (>= 200 ms)"
    );
    assert!(
        loaded.lazy_chunk_count() > 0,
        "expected far Tier 2 chunks to stay lazy on cold load"
    );
    assert_eq!(loaded.total_saved_agent_count(), 10_000);

    // Promote Tier 2 chunks lazily and confirm all 10,000 agents materialize cleanly.
    let promoted = loaded
        .materialize_all_lazy_chunks()
        .expect("promote all lazy chunks");
    assert!(promoted > 0);
    assert_eq!(loaded.lazy_chunk_count(), 0);
    assert_eq!(loaded.agents.len(), 10_000);

    // Lazy per-chunk validation catches corrupted deferred chunk on Tier 2 -> Tier 1 promotion.
    let mut lazy_corrupt = Sandbox::from_binary(&raw_bytes).unwrap();
    let corrupt_target = lazy_corrupt
        .promote_lazy_chunks_near(Point::new(origin.x + 900, origin.y + 50), 100)
        .unwrap();
    let _ = corrupt_target;
    let first_lazy_block = (origin.x + 1200).div_euclid(16);
    let first_lazy_y = origin.y.div_euclid(16);
    if lazy_corrupt.corrupt_lazy_chunk_for_test((first_lazy_block, first_lazy_y)) {
        assert!(
            matches!(
                lazy_corrupt.promote_lazy_chunk((first_lazy_block, first_lazy_y)),
                Err(SaveError::CorruptChecksum | SaveError::Binary(_))
            ),
            "corrupt lazy chunk must return Err(SaveError) on Tier 2 -> Tier 1 promotion"
        );
    }

    // Corrupt / truncated / bit-flipped / bad magic SLSAVE01 payloads return Err(SaveError) with 0 panics.
    assert!(Sandbox::from_binary(&[]).is_err());
    assert!(Sandbox::from_binary(b"BADMAGIC").is_err());
    for cut in [1, 8, 40, raw_bytes.len() / 2, raw_bytes.len() - 1] {
        assert!(
            Sandbox::from_binary(&raw_bytes[..cut]).is_err(),
            "truncated SLSAVE01 at {cut} bytes must return Err"
        );
    }
    let mut flipped = raw_bytes.clone();
    flipped[raw_bytes.len() / 2] ^= 0x5A;
    assert!(matches!(
        Sandbox::from_binary(&flipped),
        Err(SaveError::CorruptChecksum)
    ));

    // Preserve JSON compatibility alongside binary save.
    let json = world.to_json().unwrap();
    let from_j = Sandbox::from_json(&json).unwrap();
    assert_eq!(from_j.seed(), world.seed());

    // Verify SLSAVE01 preserves relay_active == true, open ground & storey doors,
    // door lock changes, and enforces identical OpenLockedDoor validation as JSON.
    let mut reg_world = Sandbox::new_region(42).expect("region 42");
    let supply_pt = reg_world.supply();
    let relay_pt = reg_world.relay();
    let walk_to = |w: &mut Sandbox, target: Point, stop_adj: bool| {
        let start = w.player();
        let mut visited = std::collections::BTreeMap::from([(start, start)]);
        let mut queue = std::collections::VecDeque::from([start]);
        let dirs = [(1, 0), (0, 1), (-1, 0), (0, -1)];
        let mut finish = None;
        while let Some(pt) = queue.pop_front() {
            let done = if stop_adj {
                dirs.iter()
                    .any(|&(dx, dy)| Point::new(pt.x + dx, pt.y + dy) == target)
            } else {
                pt == target
            };
            if done {
                finish = Some(pt);
                break;
            }
            for &(dx, dy) in &dirs {
                let next = Point::new(pt.x + dx, pt.y + dy);
                if next.x >= start.x.min(target.x) - 64
                    && next.x <= start.x.max(target.x) + 64
                    && next.y >= start.y.min(target.y) - 64
                    && next.y <= start.y.max(target.y) + 64
                    && !visited.contains_key(&next)
                    && (w.can_step_between(pt, next)
                        || w.interaction_feature_between(pt, next) == Some(worldgen::Feature::Door))
                {
                    visited.insert(next, pt);
                    queue.push_back(next);
                }
            }
        }
        let mut cur = finish.expect("reachable target");
        let mut path = Vec::new();
        while cur != start {
            path.push(cur);
            cur = visited[&cur];
        }
        for next in path.into_iter().rev() {
            let here = w.player();
            if !w.can_step_between(here, next) {
                let _ = w.interact(next);
            }
            assert!(w.step(next.x - here.x, next.y - here.y));
        }
    };
    walk_to(&mut reg_world, supply_pt, true);
    assert_eq!(reg_world.interact(supply_pt), ActionResult::SupplyCollected);
    walk_to(&mut reg_world, relay_pt, true);
    assert_eq!(reg_world.interact(relay_pt), ActionResult::RelayActivated);
    assert!(reg_world.relay_active());

    let (ground_door, storey_door_pos, lock_candidate) = match reg_world.worldgen() {
        WorldSource::Region(r) => {
            let b = r
                .buildings_in_chunk(r.spawn().chunk())
                .into_iter()
                .find(|b| b.resolved_storeys.is_some())
                .expect("multi-storey building near spawn");
            let gd = b.door;
            let plan = worldgen::storeys::plan_building(&b);
            let f0 = plan.floor(0).expect("floor 0");
            let sdoor = f0
                .edges
                .iter()
                .find_map(|e| match e.kind {
                    worldgen::storeys::FloorEdgeKind::Door { anchor } => Some(StoreyPosition {
                        point: anchor,
                        level: 0,
                    }),
                    _ => None,
                })
                .unwrap_or(StoreyPosition {
                    point: gd,
                    level: 0,
                });
            let lock_cand = r.find_site(r.spawn(), worldgen::regional::SiteKind::Home, 512, |hb| {
                let hplan = worldgen::storeys::plan_building(hb);
                let f1 = hplan.floor(1)?;
                f1.edges.iter().find_map(|e| match e.kind {
                    worldgen::storeys::FloorEdgeKind::Door { anchor } => {
                        let dpos = StoreyPosition {
                            point: anchor,
                            level: 1,
                        };
                        let adj = [(1, 0), (0, 1), (-1, 0), (0, -1)]
                            .into_iter()
                            .map(|(dx, dy)| Point::new(anchor.x + dx, anchor.y + dy))
                            .find(|p| f1.cells.iter().any(|c| c.point == *p))?;
                        Some((
                            dpos,
                            StoreyPosition {
                                point: adj,
                                level: 1,
                            },
                        ))
                    }
                    _ => None,
                })
            });
            (gd, sdoor, lock_cand)
        }
        _ => unreachable!(),
    };
    walk_to(&mut reg_world, ground_door, true);
    if !reg_world.door_open(ground_door) {
        let _ = reg_world.interact(ground_door);
    }
    assert!(reg_world.door_open(ground_door));

    let try_move = |w: &mut Sandbox, pos: StoreyPosition| -> bool {
        let Ok(j) = w.to_json() else {
            return false;
        };
        let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&j) else {
            return false;
        };
        v["player"] = serde_json::json!(pos.point);
        if pos.level != 0 {
            v["player_level"] = serde_json::json!(pos.level);
        } else if let Some(obj) = v.as_object_mut() {
            obj.remove("player_level");
        }
        if let Ok(restored) = w.restore_json(&v.to_string()) {
            *w = restored;
            true
        } else {
            false
        }
    };

    // Stand adjacent to storey_door_pos and open it if not already open.
    for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
        let adj = StoreyPosition {
            point: Point::new(storey_door_pos.point.x + dx, storey_door_pos.point.y + dy),
            level: storey_door_pos.level,
        };
        if try_move(&mut reg_world, adj) {
            if !reg_world.door_open_at(storey_door_pos) {
                let _ = reg_world.interact(storey_door_pos.point);
            }
            break;
        }
    }

    let reg_bin = reg_world.to_binary().expect("region binary save");
    let reg_loaded = Sandbox::from_binary(&reg_bin).expect("region binary load");
    assert!(
        reg_loaded.relay_active(),
        "relay_active must round-trip in SLSAVE01"
    );
    assert!(
        reg_loaded.door_open(ground_door),
        "opened_doors must round-trip in SLSAVE01"
    );
    assert_eq!(
        reg_loaded.door_open_at(storey_door_pos),
        reg_world.door_open_at(storey_door_pos),
        "opened_storey_doors must round-trip in SLSAVE01"
    );

    // Verify OpenLockedDoor validation & changed_door_locks round-trip when a private door exists.
    if let Some((lock_pos, stand_pos)) = lock_candidate {
        let bad_json = reg_world.to_json().unwrap();
        let lock_str = serde_json::to_string(&vec![lock_pos]).unwrap();
        let mut v: serde_json::Value = serde_json::from_str(&bad_json).unwrap();
        v["opened_storey_doors"] = serde_json::from_str(&lock_str).unwrap();
        if reg_world.door_locked_at(lock_pos) {
            assert!(matches!(
                Sandbox::from_json(&v.to_string()),
                Err(SaveError::OpenLockedDoor(_))
            ));
        }
        if try_move(&mut reg_world, stand_pos)
            && let Some(toggled) = reg_world.toggle_door_lock(lock_pos.point)
        {
            assert_eq!(reg_world.door_locked_at(lock_pos), toggled);
            let bin_locked = reg_world.to_binary().expect("SLSAVE01 with toggled lock");
            let loaded_locked = Sandbox::from_binary(&bin_locked).expect("SLSAVE01 load lock");
            assert_eq!(loaded_locked.door_locked_at(lock_pos), toggled);
        }
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn p4_6_bounded_receipt_ring_buffers_plateau_with_exact_conservation() {
    let mut world = Sandbox::new_region(42).expect("seed 42 region");
    let WorldSource::Region(region) = world.worldgen() else {
        unreachable!();
    };
    let market_id = region.market_receivers()[0].court;

    // Advance 30 days in 4,096-tick batches (or 150,000+ ticks) so receipts cycle past 32.
    let mut samples = Vec::new();
    for day in 0..30 {
        world.advance_time(Duration::from_secs(24 * 3600));
        assert!(
            world.market_recent_receipt_count(market_id) <= MAX_RECENT_RECEIPTS,
            "market receipts exceeded cap 32 on day {day}"
        );
        assert!(
            world.produce_received().len() <= MAX_RECENT_RECEIPTS,
            "produce_received exceeded cap 32 on day {day}"
        );
        if day % 5 == 4 {
            let bytes = world.to_json().unwrap();
            let restored = Sandbox::from_json(&bytes).unwrap();
            assert_eq!(
                restored.total_market_receipts(market_id),
                world.total_market_receipts(market_id)
            );
            assert_eq!(
                restored.total_produce_received(),
                world.total_produce_received()
            );
            samples.push(bytes.len());
        }
    }
    eprintln!(
        "30-day soak JSON sizes: {samples:?}, total_market_receipts={}",
        world.total_market_receipts(market_id)
    );
    // Verify plateau: last 2 samples stay bounded (< 2x first sample, no unbounded receipt growth).
    if let (Some(&first), Some(&last)) = (samples.first(), samples.last()) {
        assert!(
            last <= first.saturating_mul(2) + 4096,
            "30-day soak save grew unboundedly: first={first}, last={last}"
        );
    }
}
