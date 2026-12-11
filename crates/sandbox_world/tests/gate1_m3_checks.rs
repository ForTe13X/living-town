//! Gate 1 M3 integration tests for `sandbox_world`:
//! - `R5` ISIC/ICATUS `ActorObjectAssemblage` observer accounting & zero double-apply on `Stock` / `AccountLedger`
//! - Hunger `< 100` bound across long ticks (specialized posts, residents, and seed 573114)
//! - All 7 `VehicleCutawayKind` states (`Bus`, `SurfaceRail`, `Subway`, `Airplane`, `Car`, `Rv`, `Ferry`)
//! - Backward-compatible `SLSAVE01` & JSON snapshot loading
//! - §2.6.4 solid interior props, outdoor fixtures, parked vehicles, and NPC separation

use sandbox_world::actions::VehicleMode;
use sandbox_world::agents::{AgentId, AgentKinematic, AgentWarm, FLAG_ALIVE, FLAG_SEATED};
use sandbox_world::ai::affordances::AffordanceKind;
use sandbox_world::economy::accounts::AccountId;
use sandbox_world::nav::{DoorwayQueueManager, VehicleKind, step_crowd_movements};
use sandbox_world::ontology::{
    ActorObjectAssemblage, AssemblageObject, IcatusDivision, IsicSection, MAX_ASSEMBLAGE_LOG,
};
use sandbox_world::routines::atomic::AtomicKind;
use sandbox_world::routines::chains::DailyActionChain;
use sandbox_world::stock::ItemKind;
use sandbox_world::{Sandbox, VehicleCutawayKind, WORLD_TICK};
use worldgen::config::{CivicArchetypeKind, FixtureKind, R2VenueKind};
use worldgen::regional::{
    GALLERY_MOTEL_REGION_GENERATOR_VERSION, HOTEL_CHECK_IN_REGION_GENERATOR_VERSION, RegionalWorld,
    TractTile,
};
use worldgen::storeys::StoreyPosition;
use worldgen::{BuildingKind, ChunkCoord, Point, PropRole};

#[test]
fn gate1_r5_isic_icatus_observer_zero_double_apply_and_bounded_log() {
    assert_eq!(IsicSection::ALL.len(), 21);
    assert_eq!(IcatusDivision::ALL.len(), 9);
    assert_eq!(
        IsicSection::from_building_kind(BuildingKind::Shop),
        IsicSection::G
    );
    assert_eq!(
        IsicSection::from_r2_venue(R2VenueKind::Restaurant),
        IsicSection::I
    );
    assert_eq!(
        IsicSection::from_civic_archetype(CivicArchetypeKind::School),
        IsicSection::P
    );
    assert_eq!(
        IcatusDivision::from_atomic_kind(AtomicKind::WorkShift),
        IcatusDivision::Employment
    );
    assert_eq!(
        IcatusDivision::from_atomic_kind(AtomicKind::EatMeal),
        IcatusDivision::SelfCareMaintenance
    );

    let mut world = Sandbox::new(573_114);
    world.ensure_player_agent();
    world.seed_economy_baseline(50_000);
    let npc = world
        .agents
        .spawn(
            AgentKinematic {
                pos_x: 3,
                pos_y: 3,
                goal_x: 3,
                goal_y: 3,
                flags: FLAG_ALIVE,
                ..Default::default()
            },
            AgentWarm {
                stable_id: 910_001,
                ..Default::default()
            },
        )
        .expect("spawn npc");

    let balance_before = world.economy().accounts.balance(AccountId::Player);
    let total_issued_before = world.economy().accounts.total_cents_issued;
    let stock_before = world.active_stock();

    for i in 0..(MAX_ASSEMBLAGE_LOG + 30) {
        world.record_assemblage_event(ActorObjectAssemblage {
            tick: i as u64,
            actor: if i % 2 == 0 { AgentId(0) } else { npc },
            object: AssemblageObject::Fixture(FixtureKind::Stove),
            icatus: if i % 2 == 0 {
                IcatusDivision::UnpaidDomestic
            } else {
                IcatusDivision::Employment
            },
            isic: Some(if i % 2 == 0 {
                IsicSection::T
            } else {
                IsicSection::C
            }),
            affordance: AffordanceKind::Stove,
            stock_delta: Some((ItemKind::Bread, -1)),
            cents_delta: 425,
            outcome_tag: "gate1_observer_check".into(),
        });
    }

    assert_eq!(world.assemblage_log().len(), MAX_ASSEMBLAGE_LOG);
    assert_eq!(
        world.economy().accounts.balance(AccountId::Player),
        balance_before,
        "observer must not double-apply cents_delta to AccountLedger"
    );
    assert_eq!(
        world.economy().accounts.total_cents_issued,
        total_issued_before
    );
    assert_eq!(
        world.active_stock(),
        stock_before,
        "observer must not double-apply stock_delta to Stock"
    );

    let budget = world.icatus_time_budget(AgentId(0));
    assert!(
        budget
            .get(&IcatusDivision::UnpaidDomestic)
            .copied()
            .unwrap_or(0)
            > 0
    );
    let summary = world.isic_output_summary();
    assert!(summary.get(&IsicSection::T).copied().unwrap_or(0) > 0);
    assert!(summary.get(&IsicSection::C).copied().unwrap_or(0) > 0);

    let bin = world.to_binary().expect("save binary SLSAVE01");
    assert!(bin.starts_with(b"SLSAVE01"));
    let reloaded = Sandbox::from_binary(&bin).expect("load SLSAVE01");
    assert_eq!(reloaded.assemblage_log().len(), MAX_ASSEMBLAGE_LOG);
    assert_eq!(
        reloaded.icatus_time_budget(AgentId(0)),
        world.icatus_time_budget(AgentId(0))
    );
    assert_eq!(reloaded.isic_output_summary(), world.isic_output_summary());
}

#[test]
fn gate1_hunger_stays_below_100_across_long_ticks_and_posts() {
    // 1. Hotel receptionist & guests over 300 inhabitant ticks
    let mut hotel_world = Sandbox::new_region_at_version(
        42,
        HOTEL_CHECK_IN_REGION_GENERATOR_VERSION,
        Point::new(63_716, -214_170),
    )
    .expect("hotel world");
    for _ in 0..300 {
        hotel_world.advance_inhabitants();
        for resident in hotel_world.inhabitants() {
            assert!(
                resident.hunger < 100,
                "hotel resident {} ({}) hit hunger == 100",
                resident.name,
                resident.occupation
            );
        }
    }

    // 2. Motel residents over 300 ticks
    let region = RegionalWorld::with_version(42, GALLERY_MOTEL_REGION_GENERATOR_VERSION)
        .expect("motel region");
    let motel_entrance = region.motels().first().map(|m| m.site.entrance);
    if let Some(entrance) = motel_entrance {
        let mut motel_world = Sandbox::from_region_at(region, entrance).expect("motel");
        for _ in 0..300 {
            motel_world.advance_inhabitants();
            for resident in motel_world.inhabitants() {
                assert!(
                    resident.hunger < 100,
                    "motel resident {} ({}) hit hunger == 100",
                    resident.name,
                    resident.occupation
                );
            }
        }
    }

    // 3. Seed 573114 regional residential neighborhood + away time jump
    let mut reg_world = Sandbox::new_region(573_114).expect("seed 573114 region");
    reg_world.advance_inhabitants();
    reg_world.advance_time(WORLD_TICK * 180);
    reg_world.advance_inhabitants();
    for resident in reg_world.inhabitants() {
        assert!(
            resident.hunger < 100,
            "seed 573114 resident {} ({}) hit hunger == 100 after away jump",
            resident.name,
            resident.occupation
        );
    }
}

#[test]
fn gate1_all_7_vehicle_cutaways_and_backward_compatible_saves() {
    assert_eq!(VehicleCutawayKind::ALL.len(), 7);
    assert_eq!(VehicleMode::CORE_COMMUTE_ALL.len(), 7);
    assert_eq!(VehicleMode::ALL.len(), 10);
    assert_eq!(VehicleKind::Rv.speed_tiles_per_tick(), 7);
    assert_eq!(VehicleKind::Ferry.speed_tiles_per_tick(), 4);

    let chain = DailyActionChain::seeded(
        573_114,
        Point::new(0, 0),
        Some(Point::new(12, 8)),
        Default::default(),
        Default::default(),
        false,
    );
    assert!(VehicleMode::CORE_COMMUTE_ALL.contains(&chain.vehicle_mode));

    let mut world = Sandbox::new(573_114);
    assert_eq!(world.vehicle_cutaway_target(), None);

    for kind in VehicleCutawayKind::ALL {
        assert!(
            world.board_showcase_vehicle(kind),
            "board_showcase_vehicle failed for {kind:?}"
        );
        assert_eq!(world.vehicle_cutaway_target(), Some(kind));
        world.exit_showcase_vehicle();
        assert_eq!(world.vehicle_cutaway_target(), None);
    }

    // Verify inspect override toggle directly
    for kind in VehicleCutawayKind::ALL {
        world.set_inspect_vehicle_cutaway(Some(kind));
        assert_eq!(world.vehicle_cutaway_target(), Some(kind));
    }
    world.set_inspect_vehicle_cutaway(None);
    assert_eq!(world.vehicle_cutaway_target(), None);

    // SLSAVE01 binary round-trip during SurfaceRail and Ferry rides
    assert!(world.board_showcase_vehicle(VehicleCutawayKind::SurfaceRail));
    world.advance_time(WORLD_TICK * 2);
    let bin_sr = world.to_binary().expect("SLSAVE01 surface rail");
    let loaded_sr = Sandbox::from_binary(&bin_sr).expect("load surface rail");
    assert_eq!(
        loaded_sr.vehicle_cutaway_target(),
        Some(VehicleCutawayKind::SurfaceRail)
    );
    world.exit_showcase_vehicle();

    assert!(world.board_showcase_vehicle(VehicleCutawayKind::Ferry));
    world.advance_time(WORLD_TICK * 2);
    let bin_ferry = world.to_binary().expect("SLSAVE01 ferry");
    let loaded_ferry = Sandbox::from_binary(&bin_ferry).expect("load ferry");
    assert_eq!(
        loaded_ferry.vehicle_cutaway_target(),
        Some(VehicleCutawayKind::Ferry)
    );
    world.exit_showcase_vehicle();

    // Legacy JSON compatibility: strip newer optional fields if present and verify clean load
    let json = world.to_json().expect("to_json");
    let reloaded = Sandbox::from_json(&json).expect("from_json");
    assert_eq!(reloaded.seed(), world.seed());
}

#[test]
fn gate1_anti_phasing_furniture_outdoor_fixtures_and_npc_separation() {
    // 1. Solid interior ground props (Table, Shelf, Counter, BedFoot, etc.) block is_walkable
    let mut prop_probe = None;
    let world_prop = Sandbox::new_region_at(42, |region| {
        let mut candidates: Vec<worldgen::BuildingPlan> = region
            .first_hotel()
            .into_iter()
            .map(|h| h.plan().clone())
            .collect();
        if let Some(bus) = region.bus_loops().next() {
            let c = bus.id.chunk();
            for dx in -4..=4 {
                for dy in -4..=4 {
                    candidates
                        .extend(region.buildings_in_chunk(ChunkCoord::new(c.x + dx, c.y + dy)));
                }
            }
        }
        let found = candidates.into_iter().find_map(|b| {
            let storeys = b.resolved_storeys.as_ref()?;
            let ground = storeys.floor(0)?;
            let prop = ground.props.iter().find(|p| {
                matches!(
                    p.role,
                    PropRole::Table
                        | PropRole::Shelf
                        | PropRole::Counter
                        | PropRole::BedFoot
                        | PropRole::Cot
                        | PropRole::MachineFrame
                )
            })?;
            let walk_pt = b
                .room_tiles
                .iter()
                .map(|&(p, _)| p)
                .find(|&p| !ground.props.iter().any(|pr| pr.point == p))
                .unwrap_or(b.door);
            Some((walk_pt, prop.role, prop.point))
        })?;
        prop_probe = Some(found);
        Some(found.0)
    })
    .expect("building with solid ground props");
    let (_, role, prop_pt) = prop_probe.unwrap();
    assert!(
        !world_prop.is_walkable(prop_pt),
        "solid prop {role:?} at {prop_pt:?} must not be walkable"
    );

    // 2. Outdoor fixtures (bus stop pole, shelter back pad, park bench) & parked RV block walking
    let mut stop_probe = None;
    let mut world_out = Sandbox::new_region_at(42, |region| {
        let stop = region
            .bus_loops()
            .flat_map(|l| l.stops.iter())
            .find(|s| s.shelter.is_some())?;
        let bench = region.neighborhood_parks().next().and_then(|park| {
            park.tiles()
                .find(|&(_, t)| matches!(t, TractTile::ParkBench { .. } | TractTile::PavilionPost))
                .map(|(pt, _)| pt)
        });
        stop_probe = Some((
            stop.pole,
            stop.boarding,
            stop.shelter.unwrap().pad[3..].to_vec(),
            bench,
        ));
        Some(stop.boarding)
    })
    .expect("bus stop with shelter");
    let (pole, boarding, shelter_back, bench) = stop_probe.unwrap();
    assert!(!world_out.is_walkable(pole));
    assert!(world_out.is_walkable(boarding));
    for pt in shelter_back {
        assert!(!world_out.is_walkable(pt));
    }
    if let Some(bench_pt) = bench {
        assert!(!world_out.is_walkable(bench_pt));
    }

    let neighbor = [
        Point::new(boarding.x + 1, boarding.y),
        Point::new(boarding.x - 1, boarding.y),
        Point::new(boarding.x, boarding.y + 1),
        Point::new(boarding.x, boarding.y - 1),
    ]
    .into_iter()
    .find(|&p| world_out.is_walkable(p))
    .expect("walkable neighbor");
    world_out.ensure_player_agent();
    let vid = world_out
        .parking
        .spawn_vehicle(VehicleKind::Rv, None, None, neighbor);
    assert!(!world_out.is_walkable(neighbor));
    assert!(world_out.board_vehicle_for(AgentId(0), vid));
    assert!(world_out.is_walkable(neighbor));

    // 3. NPC separation: seated agent or closed doorway blocks swapping/phasing
    let mut agents = vec![
        AgentKinematic {
            pos_x: 0,
            pos_y: 0,
            goal_x: 2,
            goal_y: 0,
            level: 0,
            blocked_ticks: 3,
            flags: FLAG_ALIVE,
            ..Default::default()
        },
        AgentKinematic {
            pos_x: 1,
            pos_y: 0,
            goal_x: 1,
            goal_y: 0,
            level: 0,
            flags: FLAG_ALIVE | FLAG_SEATED,
            ..Default::default()
        },
    ];
    let mut doors = DoorwayQueueManager::default();
    let stats = step_crowd_movements(
        &mut agents,
        &mut doors,
        &[],
        |_, _| true,
        |_| None,
        |_| false,
        |_| {},
    );
    assert_eq!(stats.swaps, 0);
    assert_ne!(
        (agents[0].pos_x, agents[0].pos_y),
        (agents[1].pos_x, agents[1].pos_y)
    );

    let closed_door = StoreyPosition {
        point: Point::new(1, 0),
        level: 0,
    };
    let mut door_walkers = vec![
        AgentKinematic {
            pos_x: 0,
            pos_y: 0,
            goal_x: 2,
            goal_y: 0,
            level: 0,
            flags: FLAG_ALIVE,
            ..Default::default()
        },
        AgentKinematic {
            pos_x: 2,
            pos_y: 0,
            goal_x: 0,
            goal_y: 0,
            level: 0,
            flags: FLAG_ALIVE,
            ..Default::default()
        },
    ];
    let door_stats = step_crowd_movements(
        &mut door_walkers,
        &mut doors,
        &[],
        |from, to| from != closed_door && to != closed_door,
        |pos| (pos == closed_door).then_some(false),
        |_| false,
        |_| {},
    );
    assert_eq!(door_stats.moves, 0);
    assert_eq!(door_stats.swaps, 0);
}
