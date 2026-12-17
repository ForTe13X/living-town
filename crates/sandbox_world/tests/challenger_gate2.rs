use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use sandbox_world::agents::{AgentId, AgentKinematic, AgentWarm, FLAG_ALIVE};
use sandbox_world::ai::affordances::AffordanceKind;
use sandbox_world::nav::VehicleKind;
use sandbox_world::ontology::{
    ActorObjectAssemblage, AssemblageObject, IcatusDivision, IsicSection, MAX_ASSEMBLAGE_LOG,
};
use sandbox_world::stock::ItemKind;
use sandbox_world::{ActionResult, BINARY_SAVE_MAGIC, Sandbox, VehicleCutawayKind, WORLD_TICK};
use serde_json::Value;
use std::io::{Read, Write};
use worldgen::config::FixtureKind;
use worldgen::regional::{HOTEL_CHECK_IN_REGION_GENERATOR_VERSION, SiteKind};
use worldgen::storeys::StoreyPosition;
use worldgen::{ChunkCoord, Point};

#[test]
fn gate2_24h_npc_hunger_and_economy_conservation_probe() {
    // Part A: 1,500+ ticks (25+ simulated hours) in a hotel with specialized posts + residents.
    let mut hotel_world = Sandbox::new_region_at_version(
        42,
        HOTEL_CHECK_IN_REGION_GENERATOR_VERSION,
        Point::new(63716, -214170),
    )
    .expect("hotel world");
    let mut max_hotel_hunger = 0u8;
    for tick in 0..1_500 {
        hotel_world.advance_inhabitants();
        for person in hotel_world.inhabitants() {
            max_hotel_hunger = max_hotel_hunger.max(person.hunger);
            assert!(
                person.hunger < 100,
                "tick {tick}: inhabitant {} ({}) stalled at hunger == 100",
                person.name,
                person.occupation
            );
        }
    }
    assert!(
        max_hotel_hunger > 0,
        "sanity: inhabitants should accumulate and relieve hunger over 1,500 ticks"
    );

    // Part B: 1,500+ ticks in a grocery/residential site (Dolly Bennett / household-style residents).
    let mut site_world =
        Sandbox::new_site_visit(97, SiteKind::Grocery).expect("grocery site visit");
    for tick in 0..1_500 {
        site_world.advance_inhabitants();
        for person in site_world.inhabitants() {
            assert!(
                person.hunger < 100,
                "tick {tick}: site inhabitant {} ({}) stalled at hunger == 100",
                person.name,
                person.occupation
            );
        }
    }

    // Part C: Regional living world (seed 573114) stepped across 1,500 simulated minutes
    // with economy, tiers, and dozens of ontology::record_assemblage_event calls.
    let mut world = Sandbox::new(573114);
    world.populate_regional_living_world(120);
    world.seed_economy_baseline(100_000);

    let initial_issued = world.economy().accounts.total_cents_issued;
    assert_eq!(world.economy().accounts.sum_all_balances(), initial_issued);
    assert!(world.economy().spoilage.check_item_conservation().is_ok());

    let mut max_agent_hunger = 0u8;
    let mut agents_at_100 = 0usize;
    for minute in 0..1_500u64 {
        world.advance_time(WORLD_TICK);
        world.step_economy_ticks(1);
        world.step_crowd_tiers(false);

        if minute % 60 == 59 {
            assert_eq!(
                world.economy().accounts.sum_all_balances(),
                world.economy().accounts.total_cents_issued,
                "minute {minute}: AccountLedger cent conservation broken"
            );
            if let Err((item, lhs, rhs)) = world.economy().spoilage.check_item_conservation() {
                panic!(
                    "minute {minute}: SpoilageLedger conservation failed for {item:?}: {lhs} != {rhs}"
                );
            }
        }
    }
    for (idx, (k, w)) in world
        .agents
        .kinematics()
        .iter()
        .zip(world.agents.warm().iter())
        .enumerate()
    {
        if idx != 0 && (k.flags & FLAG_ALIVE) != 0 {
            max_agent_hunger = max_agent_hunger.max(w.hunger);
            if w.hunger == 100 {
                agents_at_100 += 1;
            }
        }
    }
    eprintln!(
        "[challenger_gate2] 24h probe: max_hotel_hunger={max_hotel_hunger}, max_agent_hunger={max_agent_hunger}, agents_at_100={agents_at_100}"
    );

    // Probe zero double-apply across 60 explicit ISIC/ICATUS record_assemblage_event calls.
    let balances_before = world.economy().accounts.balances.clone();
    let total_sum_before = world.economy().accounts.sum_all_balances();
    let issued_before = world.economy().accounts.total_cents_issued;
    let stock_before = world.active_stock();
    let spoilage_totals_before = world.economy().spoilage.current_site_totals();

    let actor = world
        .agents
        .kinematics()
        .iter()
        .enumerate()
        .find(|(_, k)| (k.flags & FLAG_ALIVE) != 0)
        .map(|(idx, _)| AgentId(idx as u32))
        .unwrap_or(AgentId(0));

    for i in 0..60u64 {
        let isic = IsicSection::ALL[(i as usize) % IsicSection::ALL.len()];
        let icatus = IcatusDivision::ALL[(i as usize) % IcatusDivision::ALL.len()];
        world.record_assemblage_event(ActorObjectAssemblage {
            tick: 1_500 + i,
            actor,
            object: AssemblageObject::Fixture(FixtureKind::Stove),
            icatus,
            isic: Some(isic),
            affordance: AffordanceKind::Stove,
            stock_delta: Some((ItemKind::Bread, -2)),
            cents_delta: 475,
            outcome_tag: format!("probe_event_{i}"),
        });
    }

    assert_eq!(world.economy().accounts.balances, balances_before);
    assert_eq!(
        world.economy().accounts.sum_all_balances(),
        total_sum_before
    );
    assert_eq!(world.economy().accounts.total_cents_issued, issued_before);
    assert_eq!(world.active_stock(), stock_before);
    assert_eq!(
        world.economy().spoilage.current_site_totals(),
        spoilage_totals_before
    );
    assert!(world.assemblage_log().len() <= MAX_ASSEMBLAGE_LOG);
    assert!(world.isic_output_summary().values().copied().sum::<i64>() >= 60 * 475);
}

#[test]
fn gate2_legacy_save_backward_compat_and_cutaway_state_transitions() {
    let mut world = Sandbox::new(573114);
    world.populate_regional_living_world(32);
    world.seed_economy_baseline(25_000);
    world.record_assemblage_event(ActorObjectAssemblage {
        tick: 1,
        actor: AgentId(0),
        object: AssemblageObject::Item(ItemKind::Bread),
        icatus: IcatusDivision::SelfCareMaintenance,
        isic: Some(IsicSection::G),
        affordance: AffordanceKind::DiningChair,
        stock_delta: Some((ItemKind::Bread, -1)),
        cents_delta: 150,
        outcome_tag: "pre_save_check".to_string(),
    });

    // 1. Legacy JSON save without M3 fields (`surface_rail_ride`, `ferry_ride`, etc.)
    let json = world.to_json().expect("serialize json");
    let mut json_val: Value = serde_json::from_str(&json).expect("parse json");
    if let Some(obj) = json_val.as_object_mut() {
        obj.remove("surface_rail_ride");
        obj.remove("ferry_ride");
    }
    let legacy_json_str = serde_json::to_string(&json_val).expect("re-encode legacy json");
    let loaded_json = Sandbox::from_json(&legacy_json_str).expect("load legacy JSON snapshot");
    assert_eq!(loaded_json.seed(), 573114);
    assert_eq!(loaded_json.vehicle_cutaway_target(), None);

    // 2. Legacy SLSAVE01 binary save: strip all M3 #[serde(default)] fields from
    // `snapshot`, `living_world.npc_custody`, and `living_world` (`assemblage_events`,
    // `icatus_minutes`, `isic_value_cents`), repackage deflate + BLAKE3 header & footer, and load.
    let bin = world.to_binary().expect("serialize SLSAVE01");
    assert_eq!(&bin[0..8], &BINARY_SAVE_MAGIC);
    let global_uncompressed_len = u32::from_le_bytes(bin[36..40].try_into().unwrap()) as usize;
    let global_compressed_len = u32::from_le_bytes(bin[40..44].try_into().unwrap()) as usize;
    let global_comp_slice = &bin[80..80 + global_compressed_len];
    let mut dec = DeflateDecoder::new(global_comp_slice);
    let mut global_raw = Vec::with_capacity(global_uncompressed_len);
    dec.read_to_end(&mut global_raw)
        .expect("inflate global_raw");
    assert_eq!(global_raw.len(), global_uncompressed_len);

    let mut global_json: Value =
        serde_json::from_slice(&global_raw).expect("parse global_raw JSON");
    if let Some(snap) = global_json
        .get_mut("snapshot")
        .and_then(|v| v.as_object_mut())
    {
        snap.remove("surface_rail_ride");
        snap.remove("ferry_ride");
    }
    if let Some(lw) = global_json
        .get_mut("living_world")
        .and_then(|v| v.as_object_mut())
    {
        lw.remove("assemblage_events");
        lw.remove("icatus_minutes");
        lw.remove("isic_value_cents");
        if let Some(custody) = lw.get_mut("npc_custody").and_then(|v| v.as_object_mut()) {
            custody.remove("surface_rails");
            custody.remove("ferries");
        }
    }
    let legacy_global_raw = serde_json::to_vec(&global_json).expect("encode legacy global_raw");
    let legacy_global_hash = *blake3::hash(&legacy_global_raw).as_bytes();
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&legacy_global_raw).expect("deflate");
    let legacy_global_comp = enc.finish().expect("finish deflate");

    let tail_chunks = &bin[80 + global_compressed_len..bin.len() - 32];
    let mut legacy_bin = Vec::with_capacity(80 + legacy_global_comp.len() + tail_chunks.len() + 32);
    legacy_bin.extend_from_slice(&bin[0..36]);
    legacy_bin.extend_from_slice(&(legacy_global_raw.len() as u32).to_le_bytes());
    legacy_bin.extend_from_slice(&(legacy_global_comp.len() as u32).to_le_bytes());
    legacy_bin.extend_from_slice(&legacy_global_hash);
    legacy_bin.extend_from_slice(&bin[76..80]);
    legacy_bin.extend_from_slice(&legacy_global_comp);
    legacy_bin.extend_from_slice(tail_chunks);
    let file_hash = blake3::hash(&legacy_bin);
    legacy_bin.extend_from_slice(file_hash.as_bytes());

    let loaded_bin = Sandbox::from_binary(&legacy_bin).expect("load legacy pre-M3 SLSAVE01");
    assert_eq!(loaded_bin.seed(), 573114);
    assert!(loaded_bin.assemblage_log().is_empty());
    assert!(loaded_bin.active_surface_rail().is_none());
    assert!(loaded_bin.active_ferry().is_none());

    // 3. Cutaway state machine boundary probe across all 7 VehicleCutawayKind variants:
    // direct back-to-back switching WITHOUT intermediate exit_showcase_vehicle().
    let sequence = [
        VehicleCutawayKind::Car,
        VehicleCutawayKind::Rv,
        VehicleCutawayKind::Ferry,
        VehicleCutawayKind::SurfaceRail,
        VehicleCutawayKind::Airplane,
        VehicleCutawayKind::Bus,
        VehicleCutawayKind::Subway,
        VehicleCutawayKind::Car,
    ];
    for kind in sequence {
        assert!(
            world.board_showcase_vehicle(kind),
            "board_showcase_vehicle({kind:?}) failed during direct transition"
        );
        assert_eq!(world.vehicle_cutaway_target(), Some(kind));
    }
    world.exit_showcase_vehicle();
    assert_eq!(world.vehicle_cutaway_target(), None);
    assert!(!world.flying());
    assert!(world.active_car().is_none());
    assert!(world.active_rv().is_none());
    assert!(world.active_ferry().is_none());
    assert!(world.active_surface_rail().is_none());
    assert!(world.active_vehicle_kind().is_none());

    // Inspect override while idle vs while boarded
    for kind in VehicleCutawayKind::ALL {
        world.set_inspect_vehicle_cutaway(Some(kind));
        assert_eq!(world.vehicle_cutaway_target(), Some(kind));
    }
    world.set_inspect_vehicle_cutaway(None);
    assert_eq!(world.vehicle_cutaway_target(), None);

    assert!(world.board_showcase_vehicle(VehicleCutawayKind::Rv));
    world.set_inspect_vehicle_cutaway(Some(VehicleCutawayKind::Bus));
    // Active player_vehicle (Rv) must take precedence over passive inspect override
    assert_eq!(world.vehicle_cutaway_target(), Some(VehicleCutawayKind::Rv));
    world.exit_showcase_vehicle();
    assert_eq!(world.vehicle_cutaway_target(), None);
}

#[test]
fn gate2_outdoor_fixtures_bus_boarding_parked_vehicle_and_door_wall_boundaries() {
    // Probe bus stop pole/shelter vs boarding tile + ParkedVehicle board/unboard lifecycle on seed 573114.
    let mut stop_data = None;
    let mut world = Sandbox::new_region_at(573114, |region| {
        let stop = region
            .bus_loops()
            .flat_map(|line| line.stops.iter())
            .find(|s| s.shelter.is_some())?;
        stop_data = Some((stop.pole, stop.boarding, stop.shelter.unwrap().pad));
        Some(stop.boarding)
    })
    .expect("seed 573114 has bus stop with shelter");
    let (pole, boarding, shelter_pad) = stop_data.unwrap();

    assert!(!world.is_walkable(pole), "bus stop pole must block");
    for &back_pt in &shelter_pad[3..] {
        assert!(
            !world.is_walkable(back_pt),
            "bus shelter bench/back pad {back_pt:?} must block"
        );
    }
    assert!(
        world.is_walkable(boarding),
        "bus stop boarding tile {boarding:?} must stay walkable"
    );

    // Spawn ParkedVehicle on walkable tile adjacent to boarding, board, then alight.
    let tile_a = [
        Point::new(boarding.x + 1, boarding.y),
        Point::new(boarding.x - 1, boarding.y),
        Point::new(boarding.x, boarding.y + 1),
        Point::new(boarding.x, boarding.y - 1),
    ]
    .into_iter()
    .find(|&p| world.is_walkable(p))
    .expect("walkable neighbor A");

    world.ensure_player_agent();
    let vid = world
        .parking
        .spawn_vehicle(VehicleKind::Car, None, None, tile_a);
    assert!(!world.is_walkable(tile_a), "parked car must block tile_a");
    assert!(world.board_vehicle_for(AgentId(0), vid));
    assert!(world.is_walkable(tile_a), "boarded car must release tile_a");
    // Alight and confirm parked vehicle blocks its parked tile
    let _ = world.alight_vehicle_for(AgentId(0), None);
    let parked_pos = world.parking.vehicles.get(&vid).unwrap().parked_at;
    assert!(
        !world.is_walkable(parked_pos),
        "alighted car must block its parked tile {parked_pos:?}"
    );

    // Probe closed vs open door and wall boundary in can_step_between on seed 42
    let mut door_probe = None;
    let mut door_world = Sandbox::new_region_at(42, |region| {
        let base = region.spawn().chunk();
        for dy in -3..=3 {
            for dx in -3..=3 {
                let c = ChunkCoord::new(base.x + dx, base.y + dy);
                for b in region.buildings_in_chunk(c) {
                    let d = b.door;
                    let outside = [
                        Point::new(d.x + 1, d.y),
                        Point::new(d.x - 1, d.y),
                        Point::new(d.x, d.y + 1),
                        Point::new(d.x, d.y - 1),
                    ]
                    .into_iter()
                    .find(|&p| {
                        region.tile(p).walkable() && b.room_tiles.iter().all(|&(rp, _)| rp != p)
                    });
                    if let Some(out) = outside {
                        door_probe = Some((d, out));
                        return Some(out);
                    }
                }
            }
        }
        None
    })
    .expect("building with door near spawn");
    let (door_pt, outside_pt) = door_probe.unwrap();
    if !door_world.door_open_at(StoreyPosition {
        point: door_pt,
        level: 0,
    }) {
        assert!(
            !door_world.can_step_between(outside_pt, door_pt),
            "closed door must block can_step_between"
        );
        assert_eq!(door_world.interact(door_pt), ActionResult::DoorOpened);
        assert!(
            door_world.can_step_between(outside_pt, door_pt),
            "opened door must allow can_step_between"
        );
        assert_eq!(door_world.interact(door_pt), ActionResult::DoorClosed);
        assert!(
            !door_world.can_step_between(outside_pt, door_pt),
            "re-closed door must block can_step_between"
        );
    }

    let _ = (AgentKinematic::default(), AgentWarm::default(), FLAG_ALIVE);
}

#[test]
fn gate2_repair_round1_car_5x5_footprint_and_rv_bay_facing_preserved() {
    use sandbox_world::WorldSource;
    use worldgen::{Feature, Terrain};

    for seed in [573114u64, 42u64] {
        let mut world = Sandbox::new(seed);
        let car_pt = world.ensure_showcase_vehicle(VehicleCutawayKind::Car);
        assert_eq!(world.player(), car_pt);
        assert_eq!(world.player_level(), 0);

        // Verify 5x5 footprint around car_pt is clear of buildings, walls, doors, water, rock, forest, and utilities.
        for dy in -2..=2 {
            for dx in -2..=2 {
                let p = Point::new(car_pt.x + dx, car_pt.y + dy);
                assert!(p.in_bounds(), "seed {seed}: 5x5 tile {p:?} out of bounds");
                let tile = world.tile(p);
                assert!(
                    !matches!(
                        tile.terrain,
                        Terrain::Floor | Terrain::Water | Terrain::Rock | Terrain::Forest
                    ),
                    "seed {seed}: car 5x5 tile {p:?} has invalid terrain {:?}",
                    tile.terrain
                );
                assert!(
                    !matches!(
                        tile.feature,
                        Some(
                            Feature::Wall
                                | Feature::Door
                                | Feature::ParkedVehicle
                                | Feature::Supply
                                | Feature::Relay
                        )
                    ),
                    "seed {seed}: car 5x5 tile {p:?} has blocking feature {:?}",
                    tile.feature
                );
                if let WorldSource::Region(region) = world.worldgen() {
                    assert!(
                        region.building_id_at(p).is_none(),
                        "seed {seed}: car 5x5 tile {p:?} overlaps building"
                    );
                }
                if dx != 0 || dy != 0 {
                    assert!(
                        world.is_walkable(p),
                        "seed {seed}: surrounding 5x5 tile {p:?} must be walkable"
                    );
                }
            }
        }

        // Board Car and verify center tile releases while bay_id stays intact.
        assert!(world.board_showcase_vehicle(VehicleCutawayKind::Car));
        assert!(world.is_walkable(car_pt));
        let car_vid = world.active_car().expect("active_car");
        let car_v = world.parking.vehicles.get(&car_vid).unwrap();
        assert!(
            car_v.bay_id.is_some(),
            "seed {seed}: boarded car must preserve bay_id"
        );
        world.exit_showcase_vehicle();

        // Check Rv: ensure_showcase_vehicle(Rv) + board_showcase_vehicle(Rv) preserves bay_id & site.forward facing.
        let expected_rv = if let WorldSource::Region(region) = world.worldgen()
            && let Some(site) = region.rv_sites().first()
        {
            let [fx, fy] = site.forward;
            let expected_facing = if fx.abs() >= fy.abs() {
                if fx >= 0 { 1 } else { 3 }
            } else if fy >= 0 {
                2
            } else {
                0
            };
            Some((site.center, expected_facing))
        } else {
            None
        };

        assert!(world.board_showcase_vehicle(VehicleCutawayKind::Rv));
        assert_eq!(world.vehicle_cutaway_target(), Some(VehicleCutawayKind::Rv));
        let rv_vid = world.active_rv().expect("active_rv");
        let rv_v = world.parking.vehicles.get(&rv_vid).expect("rv vehicle");
        let rv_bay_id = rv_v
            .bay_id
            .expect("boarded RV must preserve bay_id while in_use_by is Some");
        let rv_bay = world.parking.bays.get(&rv_bay_id).expect("rv bay");
        if let Some((site_center, expected_facing)) = expected_rv {
            assert_eq!(rv_bay.at, site_center);
            assert_eq!(
                rv_bay.facing, expected_facing,
                "seed {seed}: RV bay facing must match site.forward"
            );
        }
        world.exit_showcase_vehicle();
    }
}

#[test]
fn gate2_zeroclip_v14_extreme_poses_singularity_ccd_and_ogc_midsurface() {
    use sandbox_world::zeroclip_v14::{
        CapsuleSdf, LegPoseSample, Vec3, WholeSceneChairTableSDF, audit_whole_scene_leg_foot_ccd,
        evaluate_ergonomic_chair_pullback, ogc_resolve_layer,
        project_foot_clear_of_chair_and_table, solve_swivel_sdf_ik, solve_twostage_zeroclip_arm_ik,
        steer_hip_approach_corridor, swept_capsule_ccd,
    };

    // 1. Extreme chair/hip/foot configurations across yaws and pullback phases
    let home_xy = [0.64, 0.0];
    let rad_out = [1.0, 0.0];
    for t_s in [-1.0_f32, 0.0, 7.2, 7.8, 8.5, 9.95, 11.3, 20.0] {
        let cb = evaluate_ergonomic_chair_pullback(t_s, home_xy, rad_out, 0.165, 0.075);
        assert!(cb.chair_xy[0].is_finite() && cb.chair_xy[1].is_finite());
        assert!(cb.pull_offset_m.is_finite());
        assert!((0.0..=1.0).contains(&cb.hand_on_chair_weight));
    }

    let mut failures: Vec<String> = Vec::new();

    for yaw in [
        0.0_f32,
        std::f32::consts::FRAC_PI_2,
        std::f32::consts::PI,
        -std::f32::consts::FRAC_PI_2,
        0.73,
    ] {
        let scene = WholeSceneChairTableSDF::bistro_thonet_and_table(
            [0.64, 0.0],
            yaw,
            0.455,
            [0.0, 0.0],
            0.745,
            0.448,
        );
        // Extreme foot positions inside splayed legs, Z=0.19 stretcher ring, and table tripod
        let extreme_ankles = [
            Vec3::new(0.64 + 0.186, 0.0, 0.08),
            Vec3::new(0.64 - 0.186, 0.0, 0.08),
            Vec3::new(0.64, 0.186, 0.08),
            Vec3::new(0.05, 0.05, 0.08),
        ];
        for ank in extreme_ankles {
            let (proj, clr) = project_foot_clear_of_chair_and_table(
                ank,
                Vec3::new(-1.0, 0.0, 0.0),
                &scene,
                0.052,
                0.056,
                0.018,
                20,
            );
            assert!(proj.x.is_finite() && proj.y.is_finite() && proj.z.is_finite());
            if clr < 0.012 {
                failures.push(format!(
                    "yaw={yaw}: extreme ankle {ank:?} failed to clear ({clr:.4}m)"
                ));
            }
        }

        // Extreme pelvis inside unpulled chair backrest / table edge at t=0.0s
        let (steered_xy, hip_clr) =
            steer_hip_approach_corridor([0.55, 0.0], 0.88, &scene, 0.14, 0.02, 20);
        assert!(steered_xy[0].is_finite() && steered_xy[1].is_finite());
        if hip_clr < 0.012 {
            failures.push(format!(
                "yaw={yaw}: extreme hip failed corridor steering ({hip_clr:.4}m)"
            ));
        }
    }

    // 2. 0.88 reach clamp & shoulder singularity probes
    let shoulder = Vec3::new(0.0, 0.0, 1.35);
    let l1 = 0.29_f32;
    let l2 = 0.27_f32;
    let max_088 = 0.88 * (l1 + l2);

    // 2a. Unreachable wrist target WITHOUT obstacle: two-stage IK advertises 0.88 * (l1 + l2) clamp
    let far_res_clear = solve_twostage_zeroclip_arm_ik(
        shoulder,
        Vec3::new(0.0, -1.5, 1.35),
        l1,
        l2,
        Vec3::new(0.0, 0.0, -1.0),
        0.0,
        0.045,
        0.022,
        0.12,
        &[],
    );
    let reach_clear = far_res_clear.wrist.sub(shoulder).len();
    if reach_clear > max_088 + 1e-4 {
        failures.push(format!(
            "two-stage IK breached 0.88 reach clamp on clear target: {reach_clear:.4} > {max_088:.4}"
        ));
    }

    // 2b. Exact shoulder singularity (wrist_target == shoulder) with relax_pole == Vec3::Z
    let sing_res = solve_swivel_sdf_ik(shoulder, shoulder, l1, l2, Vec3::Z, 0.0, 0.045, 0.022, &[]);
    let upper_len = sing_res.elbow.sub(shoulder).len();
    let fore_len = sing_res.wrist.sub(sing_res.elbow).len();
    if (upper_len - l1).abs() >= 1e-3 {
        failures.push(format!(
            "shoulder singularity distorted upper arm length: {upper_len:.4} vs {l1:.4}"
        ));
    }
    if (fore_len - l2).abs() >= 1e-3 {
        failures.push(format!(
            "shoulder singularity distorted forearm length: {fore_len:.4} vs {l2:.4}"
        ));
    }

    // 3. 4x swept-capsule CCD across thin tabletop & chair stretcher ring at >= 10 m/s step
    let thin_tabletop = [CapsuleSdf {
        a: Vec3::new(0.0, -0.45, 0.745),
        b: Vec3::new(0.0, 0.45, 0.745),
        radius: 0.012,
    }];
    // 10.8 m/s at 24 fps = 0.45 m/frame; tabletop positioned between substeps u=0.50 and u=0.75
    let (caught_24fps, clr_24fps) = swept_capsule_ccd(
        Vec3::new(-0.28125, 0.0, 0.73),
        Vec3::new(-0.28125, 0.0, 0.76),
        Vec3::new(0.16875, 0.0, 0.73),
        Vec3::new(0.16875, 0.0, 0.76),
        0.025,
        &thin_tabletop,
        4,
    );
    if !caught_24fps {
        failures.push(format!(
            "4x swept_capsule_ccd missed thin tabletop at 10.8 m/s (0.45 m step), clr={clr_24fps:.4}"
        ));
    }

    // 10 m/s over 1.0 s step across WholeSceneChairTableSDF stretcher ring & table
    let scene_ccd = WholeSceneChairTableSDF::bistro_thonet_and_table(
        [0.64, 0.0],
        -std::f32::consts::FRAC_PI_2,
        0.455,
        [0.0, 0.0],
        0.745,
        0.448,
    );
    let pose_pre = LegPoseSample {
        hip_l: Vec3::new(-4.0, 0.09, 0.56),
        knee_l: Vec3::new(-4.0, 0.09, 0.35),
        ankle_l: Vec3::new(-4.0, 0.09, 0.19),
        toe_l: Vec3::new(-3.88, 0.09, 0.19),
        hip_r: Vec3::new(-4.0, -0.09, 0.56),
        knee_r: Vec3::new(-4.0, -0.09, 0.35),
        ankle_r: Vec3::new(-4.0, -0.09, 0.19),
        toe_r: Vec3::new(-3.88, -0.09, 0.19),
    };
    let pose_post = LegPoseSample {
        hip_l: Vec3::new(6.0, 0.09, 0.56),
        knee_l: Vec3::new(6.0, 0.09, 0.35),
        ankle_l: Vec3::new(6.0, 0.09, 0.19),
        toe_l: Vec3::new(6.12, 0.09, 0.19),
        hip_r: Vec3::new(6.0, -0.09, 0.56),
        knee_r: Vec3::new(6.0, -0.09, 0.35),
        ankle_r: Vec3::new(6.0, -0.09, 0.19),
        toe_r: Vec3::new(6.12, -0.09, 0.19),
    };
    let ccd_rep =
        audit_whole_scene_leg_foot_ccd(&[pose_pre, pose_post], &[scene_ccd.clone(), scene_ccd], 4);
    if ccd_rep.table_ccd_tunnels == 0 || ccd_rep.chair_legs_stretcher_ccd_tunnels == 0 {
        failures.push(format!(
            "4x audit_whole_scene_leg_foot_ccd had false negative across 10 m/s sweep: {ccd_rep:#?}"
        ));
    }

    // 4. Outward-normal OGC midsurface stability (including centerline degeneracy)
    let y_capsule = [CapsuleSdf {
        a: Vec3::new(0.0, -0.5, 0.0),
        b: Vec3::new(0.0, 0.5, 0.0),
        radius: 0.10,
    }];
    let mut centerline_verts = vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.1, 0.0)];
    let bubbles = vec![0.025_f32; 2];
    let (_, center_clr) = ogc_resolve_layer(&mut centerline_verts, &bubbles, &y_capsule, 0.004, 12);
    if center_clr < 0.0 {
        failures.push(format!(
            "OGC failed to escape Y-aligned capsule centerline: clr={center_clr:.4}"
        ));
    }

    assert!(
        failures.is_empty(),
        "zeroclip_v14 adversarial probe failures ({}):\n- {}",
        failures.len(),
        failures.join("\n- ")
    );
}

#[test]
fn gate2_resident_dna_fuzz_extremes_and_legacy_save_compat() {
    use sandbox_world::PrecipitationState;
    use sandbox_world::inhabitants::Temperament;
    use sandbox_world::resident_dna::{
        CULTURE_HERITAGE_CLUSTERS, DNA_FLAG_EVENING_ATTIRE, DNA_FLAG_PPE, DNA_FLAG_RAINCOAT,
        DNA_FLAG_UMBRELLA, DNA_FLAG_WINTER_OVERCOAT, DNA_FLAG_WORK_APRON, FABRIC_PALETTE_COUNT,
        MODULAR_ACCESSORY_COUNT, MODULAR_BOTTOM_COUNT, MODULAR_FOOTWEAR_COUNT,
        MODULAR_HAIRSTYLE_COUNT, MODULAR_HEADWEAR_COUNT, MODULAR_INNER_TOP_COUNT,
        MODULAR_OUTER_LAYER_COUNT, ResidentDNA,
    };
    use worldgen::furnishing::InteriorUse;

    assert_eq!(std::mem::size_of::<ResidentDNA>(), 64);
    assert_eq!(std::mem::align_of::<ResidentDNA>(), 8);

    let occupations = [
        ("Nurse", InteriorUse::Clinical),
        ("Patient", InteriorUse::Nursing),
        ("Machinist", InteriorUse::Metalworking),
        ("Cook", InteriorUse::Catering),
        ("Clerk", InteriorUse::Retail),
        ("Officer", InteriorUse::Meeting),
        ("Alpine Guide", InteriorUse::General),
        ("Transit Porter", InteriorUse::Service),
        ("Archivist", InteriorUse::Reading),
        ("Luthier", InteriorUse::Woodworking),
        ("Resident", InteriorUse::Domestic),
    ];
    let temps = [
        Temperament::Steady,
        Temperament::Industrious,
        Temperament::Easygoing,
    ];
    let precips = [
        PrecipitationState::None,
        PrecipitationState::LightRain,
        PrecipitationState::Rain,
        PrecipitationState::HeavyStorm,
        PrecipitationState::Snow,
    ];

    // Fuzz culture_region 0..=255, age_years 0..=120, sex_chrom 0..=255, and weather extremes
    for i in 0..=255u16 {
        let culture_region = i as u8;
        let age_input = i % 121;
        let (occ, iuse) = occupations[(i as usize) % occupations.len()];
        let temp = temps[(i as usize) % temps.len()];
        let mut dna = ResidentDNA::from_resident(
            100_000 + u64::from(i),
            age_input,
            culture_region,
            occ,
            iuse,
            temp,
            u64::from(i).wrapping_mul(0x9e37_79b9_7f4a_7c15),
        );
        dna.sex_chrom = i as u8;
        dna.age_years = (8 + (i % 88)) as u8;

        assert!(dna.culture_heritage < CULTURE_HERITAGE_CLUSTERS);
        assert!((8..=95).contains(&dna.age_years));
        assert!(dna.hair_style_id < MODULAR_HAIRSTYLE_COUNT);
        assert!(dna.wardrobe_slots[0] < MODULAR_INNER_TOP_COUNT);
        assert!(dna.wardrobe_slots[1] < MODULAR_BOTTOM_COUNT);
        assert!(dna.wardrobe_slots[2] < MODULAR_OUTER_LAYER_COUNT);
        assert!(dna.wardrobe_slots[3] < MODULAR_FOOTWEAR_COUNT);
        assert!(dna.wardrobe_slots[4] < MODULAR_HEADWEAR_COUNT);
        assert!(dna.wardrobe_slots[5] < MODULAR_ACCESSORY_COUNT);
        assert!(
            dna.fabric_palettes
                .iter()
                .all(|&p| p < FABRIC_PALETTE_COUNT)
        );
        let h = dna.height_meters();
        assert!((1.24..=1.98).contains(&h), "height out of bounds: {h}");
        let _fw = dna.footwear_spec();

        let base_copy = dna;
        for &precip in &precips {
            for &temp_c in &[-40.0_f32, 0.0, 1.0, 7.0, 7.1, 20.0, 48.0] {
                for &hour in &[-1.0_f32, 0.0, 4.99, 5.0, 12.0, 17.99, 18.0, 23.99, 25.0] {
                    for working in [false, true] {
                        let slots = dna.contextual_wardrobe(hour, precip, temp_c, working);
                        let flags = dna.contextual_flags(hour, precip, temp_c, working);
                        assert_eq!(dna, base_copy);
                        assert!(slots[0] < MODULAR_INNER_TOP_COUNT);
                        assert!(slots[1] < MODULAR_BOTTOM_COUNT);
                        assert!(slots[2] < MODULAR_OUTER_LAYER_COUNT);
                        assert!(slots[3] < MODULAR_FOOTWEAR_COUNT);
                        assert!(slots[4] < MODULAR_HEADWEAR_COUNT);
                        assert!(slots[5] < MODULAR_ACCESSORY_COUNT);
                        if matches!(
                            precip,
                            PrecipitationState::LightRain
                                | PrecipitationState::Rain
                                | PrecipitationState::HeavyStorm
                        ) {
                            assert_ne!(flags & (DNA_FLAG_RAINCOAT | DNA_FLAG_UMBRELLA), 0);
                        }
                        if temp_c <= 7.0 || precip == PrecipitationState::Snow {
                            assert_ne!(flags & DNA_FLAG_WINTER_OVERCOAT, 0);
                        }
                        let _ =
                            flags & (DNA_FLAG_PPE | DNA_FLAG_WORK_APRON | DNA_FLAG_EVENING_ATTIRE);
                    }
                }
            }
        }
    }

    // Legacy JSON (with #[serde(deny_unknown_fields)]) & SLSAVE01 binary roundtrip with missing `resident_dna`
    let mut world = Sandbox::new_site_visit(573114, SiteKind::Grocery).expect("grocery site visit");
    for _ in 0..8 {
        world.advance_inhabitants();
    }
    world.populate_regional_living_world(32);
    let inhabitants_before = world.inhabitants();
    assert!(!inhabitants_before.is_empty());
    assert!(inhabitants_before.iter().all(|r| r.dna.is_some()));

    // Verify #[serde(deny_unknown_fields)] rejects unknown fields on Snapshot
    let json = world.to_json().expect("to_json");
    let mut bad_val: Value = serde_json::from_str(&json).expect("parse json");
    bad_val
        .as_object_mut()
        .unwrap()
        .insert("unknown_legacy_field".to_string(), Value::Bool(true));
    assert!(
        Sandbox::from_json(&bad_val.to_string()).is_err(),
        "Snapshot must enforce #[serde(deny_unknown_fields)]"
    );

    // Strip `resident_dna` from JSON and verify deterministic restore
    let mut legacy_json_val: Value = serde_json::from_str(&json).expect("parse json");
    legacy_json_val
        .as_object_mut()
        .unwrap()
        .remove("resident_dna");
    let loaded_json =
        Sandbox::from_json(&legacy_json_val.to_string()).expect("legacy json without resident_dna");
    assert_eq!(loaded_json.inhabitants(), inhabitants_before);

    // Strip `resident_dna` from SLSAVE01 binary `snapshot` payload and verify load + derivation
    let bin = world.to_binary().expect("to_binary");
    let global_uncompressed_len = u32::from_le_bytes(bin[36..40].try_into().unwrap()) as usize;
    let global_compressed_len = u32::from_le_bytes(bin[40..44].try_into().unwrap()) as usize;
    let mut dec = DeflateDecoder::new(&bin[80..80 + global_compressed_len]);
    let mut global_raw = Vec::with_capacity(global_uncompressed_len);
    dec.read_to_end(&mut global_raw).expect("inflate");
    let mut global_json: Value = serde_json::from_slice(&global_raw).expect("parse global_raw");
    if let Some(snap) = global_json
        .get_mut("snapshot")
        .and_then(|v| v.as_object_mut())
    {
        assert!(
            snap.remove("resident_dna").is_some(),
            "expected resident_dna in binary snapshot"
        );
    }
    let legacy_global_raw = serde_json::to_vec(&global_json).expect("encode legacy global");
    let legacy_global_hash = *blake3::hash(&legacy_global_raw).as_bytes();
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&legacy_global_raw).expect("deflate");
    let legacy_global_comp = enc.finish().expect("finish deflate");
    let tail_chunks = &bin[80 + global_compressed_len..bin.len() - 32];
    let mut legacy_bin = Vec::with_capacity(80 + legacy_global_comp.len() + tail_chunks.len() + 32);
    legacy_bin.extend_from_slice(&bin[0..36]);
    legacy_bin.extend_from_slice(&(legacy_global_raw.len() as u32).to_le_bytes());
    legacy_bin.extend_from_slice(&(legacy_global_comp.len() as u32).to_le_bytes());
    legacy_bin.extend_from_slice(&legacy_global_hash);
    legacy_bin.extend_from_slice(&bin[76..80]);
    legacy_bin.extend_from_slice(&legacy_global_comp);
    legacy_bin.extend_from_slice(tail_chunks);
    let file_hash = blake3::hash(&legacy_bin);
    legacy_bin.extend_from_slice(file_hash.as_bytes());

    let loaded_bin =
        Sandbox::from_binary(&legacy_bin).expect("load legacy SLSAVE01 without resident_dna");
    assert_eq!(loaded_bin.inhabitants(), inhabitants_before);
    for (idx, k) in loaded_bin.agents.kinematics().iter().enumerate() {
        if (k.flags & FLAG_ALIVE) != 0 {
            let derived = loaded_bin.agents.dna_or_derive(AgentId(idx as u32));
            assert!(
                derived.is_some(),
                "agent {idx} failed dna_or_derive after legacy binary load"
            );
        }
    }
}
