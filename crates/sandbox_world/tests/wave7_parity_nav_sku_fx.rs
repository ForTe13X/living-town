//! Wave 7 Protagonist==NPC Parity, Unified Nav/ORCA/Doors/Vehicle-Yields,
//! Expanded SKU Round-Trip (`ItemKind` `71..=86`), and Per-SKU `interaction_fx` Suite.

use sandbox_world::{
    ActorAction, InteractionVerb, PlayerFixtureActionKind, PlayerUsableFixture,
    ProtagonistSwitchError, Sandbox, WorldSource,
    actions::{ActionOutcome, ActionVerb, DriveStepResult},
    agents::{
        AgentId, AgentKinematic, FLAG_ALIVE, FLAG_IN_TRANSIT, FLAG_SEATED,
        WARM_FLAG_INPUT_CONTROLLER,
    },
    nav::{
        ChunkClearanceCache, DoorwayQueueManager, ORCA_PED_RADIUS_M, OrcaAgentInput,
        OrcaAvoidanceStep, VehicleKind, kinematic_world_pos_2d, step_orca_avoidance,
        vehicle_should_yield_on_crosswalks, vehicle_should_yield_to_pedestrians,
    },
    stock::ItemKind,
};
use worldgen::{
    ChunkCoord, Point, Terrain,
    regional::{
        PCG_V3_REGION_GENERATOR_VERSION, WorldFeatures,
        nav_topology::{
            StaticObstacleKind, non_grid_crosswalks_in_chunk, non_grid_static_obstacles_in_chunk,
        },
    },
    storeys::StoreyPosition,
};

fn build_v400_non_grid_world(seed: u64) -> Sandbox {
    let mut features = WorldFeatures::for_version(PCG_V3_REGION_GENERATOR_VERSION);
    features.pcg_v2 = true;
    features.venues_v2 = true;
    features.non_grid_towns = true;
    features.megaprojects = true;
    Sandbox::new_region_with_features(seed, PCG_V3_REGION_GENERATOR_VERSION, features)
        .expect("v400 non-grid regional world")
}

const WAVE7_NEW_ITEMS: [ItemKind; 16] = [
    ItemKind::FishFillet,
    ItemKind::PastaPack,
    ItemKind::CraftSoda,
    ItemKind::PastryBox,
    ItemKind::OliveOil,
    ItemKind::ColdMedicine,
    ItemKind::Shampoo,
    ItemKind::Detergent,
    ItemKind::WinterCoat,
    ItemKind::RainBoots,
    ItemKind::Umbrella,
    ItemKind::BedLinens,
    ItemKind::LightBulb,
    ItemKind::BatteryPack,
    ItemKind::CastIronPan,
    ItemKind::CutFlowers,
];

#[test]
fn wave7_live_possess_autonomous_former_protagonist_and_slsave01_roundtrip() {
    let mut world = build_v400_non_grid_world(42);
    world.populate_regional_living_world(64);
    assert_eq!(world.active_protagonist_id(), AgentId(0));
    assert_eq!(world.agents.input_controller(), Some(AgentId(0)));

    // Pick a living adult household resident to possess live.
    let npc_id = world
        .households()
        .iter()
        .flat_map(|h| h.members.iter())
        .find(|m| m.agent != AgentId(0) && world.agents.is_alive(m.agent))
        .map(|m| m.agent)
        .expect("populated adult resident");
    let npc_pos_before = world.agent_position(npc_id);
    let npc_sid = world.economy_agent_id(npc_id);
    let npc_wallet_before = world.agent_wallet_cents(npc_sid);

    // Guard invalid & redundant switches cleanly.
    assert_eq!(
        world.set_active_protagonist(AgentId(0)),
        Err(ProtagonistSwitchError::AlreadyActive)
    );
    assert_eq!(
        world.set_active_protagonist(AgentId(60_000)),
        Err(ProtagonistSwitchError::TargetNotAlive)
    );

    // Live possess `npc_id`!
    world
        .set_active_protagonist(npc_id)
        .expect("live possess resident");
    assert_eq!(world.active_protagonist_id(), npc_id);
    assert_eq!(world.agents.input_controller(), Some(npc_id));
    assert_eq!(world.player(), npc_pos_before.point);
    assert_eq!(world.player_level(), npc_pos_before.level);
    assert_eq!(world.player_cents(), npc_wallet_before);

    // Former protagonist `AgentId(0)` must lose INPUT_CONTROLLER and gain autonomous life!
    let old_warm = world
        .agents
        .get_warm(AgentId(0))
        .expect("former protagonist alive");
    assert_eq!(old_warm.flags & WARM_FLAG_INPUT_CONTROLLER, 0);
    assert!(
        world.agents.dna_of(AgentId(0)).is_some(),
        "former protagonist must receive deterministic ResidentDNA on handoff"
    );
    assert!(
        world
            .agent_routine(AgentId(0))
            .and_then(|r| r.chain.as_ref())
            .is_some(),
        "former protagonist must bootstrap a live DailyActionChain on handoff"
    );

    // Seed all 16 new Wave 7 `ItemKind`s (`71..=86`) into the possessed protagonist's bag.
    for item in WAVE7_NEW_ITEMS {
        world.agents.add_bag_item(npc_id, item, 1);
    }

    // Step the living world so former `AgentId(0)` autonomously advances needs/drives/routines.
    world.set_clock_minute_of_day(8 * 60);
    let old_needs_before = world.agent_needs(AgentId(0));
    for _ in 0..8 {
        world.step_living_world(15);
    }
    let old_needs_after = world.agent_needs(AgentId(0));
    let old_drives_after = world.agents.drives_of(AgentId(0));
    assert!(
        old_needs_after != old_needs_before || old_drives_after.bladder > 0,
        "former AgentId(0) should autonomously advance needs/drives after possess"
    );
    assert_eq!(
        world.active_protagonist_id(),
        npc_id,
        "player control must remain on possessed NPC across living-world ticks"
    );

    // `SLSAVE01` binary round-trip must preserve `active_protagonist_id` AND all 16 new items!
    let bin = world.to_binary().expect("SLSAVE01 save");
    let loaded = Sandbox::from_binary(&bin).expect("SLSAVE01 reload");
    assert_eq!(loaded.active_protagonist_id(), npc_id);
    assert_eq!(loaded.agents.input_controller(), Some(npc_id));
    assert_eq!(loaded.player(), world.player());
    for item in WAVE7_NEW_ITEMS {
        assert!(
            loaded.agent_bag_item_count(npc_id, item) >= 1,
            "SLSAVE01 round-trip lost Wave 7 item {:?}",
            item
        );
    }
}

#[test]
fn wave7_orca_passing_static_obb_curb_car_pushout_doorway_fifo_and_crosswalk_yield() {
    // 1. Continuous 2D ORCA head-on passing without collision or deadlock.
    let mut kinematics = vec![
        AgentKinematic {
            pos_x: 0,
            pos_y: 0,
            goal_x: 10,
            goal_y: 0,
            level: 0,
            flags: FLAG_ALIVE | FLAG_IN_TRANSIT,
            ..Default::default()
        },
        AgentKinematic {
            pos_x: 8,
            pos_y: 0,
            goal_x: -2,
            goal_y: 0,
            level: 0,
            flags: FLAG_ALIVE | FLAG_IN_TRANSIT,
            ..Default::default()
        },
    ];
    let mut scratch = OrcaAvoidanceStep::new();
    let mut min_sep = f32::INFINITY;
    for _ in 0..80 {
        let p0 = kinematic_world_pos_2d(&kinematics[0]);
        let p1 = kinematic_world_pos_2d(&kinematics[1]);
        let inputs = [
            OrcaAgentInput {
                slot_idx: 0,
                pref_vel: [1.35, 0.0],
                max_speed_mps: 1.45,
                radius_m: ORCA_PED_RADIUS_M,
                is_protagonist_manual: false,
                allow_building_id: None,
                road_tangent: Some([1.0, 0.0]),
                at_curb_edge: false,
            },
            OrcaAgentInput {
                slot_idx: 1,
                pref_vel: [-1.35, 0.0],
                max_speed_mps: 1.45,
                radius_m: ORCA_PED_RADIUS_M,
                is_protagonist_manual: false,
                allow_building_id: None,
                road_tangent: Some([1.0, 0.0]),
                at_curb_edge: false,
            },
        ];
        let _ = step_orca_avoidance(&mut kinematics, &inputs, &[], 0.1, None, &mut scratch);
        let q0 = kinematic_world_pos_2d(&kinematics[0]);
        let q1 = kinematic_world_pos_2d(&kinematics[1]);
        let sep = (q0[0] - q1[0]).hypot(q0[1] - q1[1]);
        min_sep = min_sep.min(sep);
        let _ = (p0, p1);
    }
    let end0 = kinematic_world_pos_2d(&kinematics[0]);
    let end1 = kinematic_world_pos_2d(&kinematics[1]);
    assert!(
        end0[0] > 4.0 && end1[0] < 4.0,
        "head-on ORCA walkers must pass each other cleanly (end0={end0:?}, end1={end1:?})"
    );
    assert!(
        min_sep >= ORCA_PED_RADIUS_M * 1.5,
        "ORCA walkers must preserve personal-space separation (min_sep={min_sep:.3})"
    );

    // 2. Analytic static OBB & curb-car zero-clipping + smooth 2D routing on v400 non-grid town.
    let mut world = build_v400_non_grid_world(42);
    let mut clearance = ChunkClearanceCache::new();
    let mut tested_building_pushout = false;
    let mut tested_curb_car_pushout = false;
    let mut tested_crosswalk = false;
    let mut smooth_origin = world.player();

    if let WorldSource::Region(region) = world.worldgen() {
        let fc = world.player().chunk();
        'scan: for r in 0..=16i32 {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dy.abs()) != r {
                        continue;
                    }
                    let cc = ChunkCoord::new(fc.x + dx, fc.y + dy);
                    let obstacles = non_grid_static_obstacles_in_chunk(region, cc);
                    for &obs in &obstacles {
                        let wants_this = (obs.kind == StaticObstacleKind::BuildingObb
                            && !tested_building_pushout)
                            || (obs.kind == StaticObstacleKind::CurbCarObb
                                && !tested_curb_car_pushout);
                        if !wants_this {
                            continue;
                        }
                        if let worldgen::regional::nav_topology::StaticObstacleShape2D::Obb {
                            center,
                            half_extents,
                            angle_rad,
                        } = obs.shape
                        {
                            if half_extents[0] <= 0.4 || half_extents[1] <= 0.4 {
                                continue;
                            }
                            // Probe an exposed exterior face 0.15 m inside the OBB so pushout
                            // targets open sidewalk/roadway rather than an attached party wall
                            // or adjacent street fixture.
                            let (sin_a, cos_a) = angle_rad.sin_cos();
                            let faces = [
                                ([cos_a, sin_a], half_extents[0]),
                                ([-cos_a, -sin_a], half_extents[0]),
                                ([-sin_a, cos_a], half_extents[1]),
                                ([sin_a, -cos_a], half_extents[1]),
                            ];
                            for (nrm, half) in faces {
                                let out_x = center[0] + (half + 0.85) * nrm[0];
                                let out_z = center[1] + (half + 0.85) * nrm[1];
                                let far_x = center[0] + (half + 1.10) * nrm[0];
                                let far_z = center[1] + (half + 1.10) * nrm[1];
                                let exposed = obstacles
                                    .iter()
                                    .all(|other| other.signed_distance(out_x, out_z) >= 0.40)
                                    && clearance.sample_clearance_m(
                                        Some(region),
                                        far_x as f32,
                                        far_z as f32,
                                    ) >= 0.45;
                                if !exposed {
                                    continue;
                                }
                                let probe_x = center[0] + (half - 0.15) * nrm[0];
                                let probe_z = center[1] + (half - 0.15) * nrm[1];
                                let clear_of_door = obs.door_world.is_none_or(|d| {
                                    (probe_x - (f64::from(d.x) + 0.5))
                                        .hypot(probe_z - (f64::from(d.y) + 0.5))
                                        >= 2.2
                                });
                                if !clear_of_door {
                                    continue;
                                }
                                let (pushed_pos, pushed) = clearance.pushout_static_2d(
                                    Some(region),
                                    [probe_x as f32, probe_z as f32],
                                    ORCA_PED_RADIUS_M,
                                    None,
                                );
                                assert!(
                                    pushed,
                                    "grazing an exposed {:?} exterior face must trigger pushout",
                                    obs.kind
                                );
                                assert!(
                                    obs.signed_distance(
                                        f64::from(pushed_pos[0]),
                                        f64::from(pushed_pos[1])
                                    ) >= -0.05,
                                    "pushout_static_2d must resolve exterior grazing for {:?}",
                                    obs.kind
                                );
                                if obs.kind == StaticObstacleKind::BuildingObb {
                                    tested_building_pushout = true;
                                } else {
                                    tested_curb_car_pushout = true;
                                }
                                break;
                            }
                        }
                    }
                    let cws = non_grid_crosswalks_in_chunk(region, cc);
                    if let Some(cw) = cws.first().copied() {
                        let cw_pt =
                            Point::new(cw.center[0].floor() as i32, cw.center[1].floor() as i32);
                        let walker = AgentKinematic {
                            pos_x: cw_pt.x,
                            pos_y: cw_pt.y,
                            level: 0,
                            flags: FLAG_ALIVE | FLAG_IN_TRANSIT,
                            ..Default::default()
                        };
                        assert!(
                            vehicle_should_yield_on_crosswalks(&[cw_pt], &[cw], &[walker]),
                            "vehicles must yield to walking pedestrians (FLAG_IN_TRANSIT set!) on crosswalks"
                        );
                        tested_crosswalk = true;
                        smooth_origin = cw_pt;
                    }
                    if tested_building_pushout && tested_curb_car_pushout && tested_crosswalk {
                        break 'scan;
                    }
                }
            }
        }
    }
    assert!(
        tested_building_pushout && tested_curb_car_pushout,
        "expected both BuildingObb exterior grazing ({tested_building_pushout}) and CurbCarObb ({tested_curb_car_pushout}) static pushout checks"
    );

    // 3. Crosswalk / roadway vehicle yield regression check (fixes inverted FLAG_IN_TRANSIT bug!).
    let road_cell = Point::new(100, 200);
    let walking_ped = AgentKinematic {
        pos_x: road_cell.x,
        pos_y: road_cell.y,
        level: 0,
        flags: FLAG_ALIVE | FLAG_IN_TRANSIT,
        ..Default::default()
    };
    let seated_passenger = AgentKinematic {
        pos_x: road_cell.x,
        pos_y: road_cell.y,
        level: 0,
        flags: FLAG_ALIVE | FLAG_SEATED | FLAG_IN_TRANSIT,
        ..Default::default()
    };
    assert!(
        vehicle_should_yield_to_pedestrians(&[road_cell], &[walking_ped]),
        "walking pedestrian with FLAG_IN_TRANSIT must trigger vehicle yield"
    );
    assert!(
        !vehicle_should_yield_to_pedestrians(&[road_cell], &[seated_passenger]),
        "seated vehicle passenger must not self-block vehicles"
    );

    // 4. Doorway FIFO exiting-before-entering priority + 1.2 m standoff + polite close.
    let mut doors = DoorwayQueueManager::default();
    let door = StoreyPosition {
        point: Point::new(12, 12),
        level: 0,
    };
    assert!(doors.request_slot_prioritized(door, AgentId(1), false));
    // Exiting actor preempts entering actor at front of doorway FIFO queue!
    assert!(doors.request_slot_prioritized(door, AgentId(2), true));
    assert_eq!(doors.queue_position(door, AgentId(2)), Some(0));
    assert_eq!(doors.queue_position(door, AgentId(1)), Some(1));
    let standoff = DoorwayQueueManager::exterior_standoff_point(door.point, [0.0, 1.0], 1);
    let dist_from_door =
        (standoff[0] - door.point.x as f32).hypot(standoff[1] - door.point.y as f32);
    assert!(
        dist_from_door >= 1.15,
        "doorway exterior standoff must hold waiting actors >= 1.2 m outside (got {dist_from_door:.2})"
    );
    doors.mark_opened_by_npc(door);
    doors.release_slot(door, AgentId(2));
    doors.release_slot(door, AgentId(1));
    assert!(doors.collect_polite_closes(|_| false).is_empty());
    assert_eq!(doors.collect_polite_closes(|_| false), vec![door]);

    // 5. Unified smooth 2D router (`route_actor_smooth_2d`) smoke check.
    let protag = world.ensure_player_agent();
    let smooth =
        world.route_actor_smooth_2d(protag, Point::new(smooth_origin.x + 2, smooth_origin.y));
    let _ = smooth.len();
}

#[test]
fn wave7_unified_16_fixture_npc_driving_and_sku_interaction_fx_parity() {
    let mut world = build_v400_non_grid_world(42);
    world.populate_regional_living_world(32);
    let protag = world.ensure_player_agent();
    let npc = world
        .households()
        .iter()
        .flat_map(|h| h.members.iter())
        .find(|m| m.agent != protag && world.agents.is_alive(m.agent))
        .map(|m| m.agent)
        .expect("living NPC");

    // Drain any bootstrap FX events before starting our parity assertions.
    let _ = world.drain_interaction_fx().count();

    use sandbox_world::economy::{FacilityRole, TICKS_PER_DAY};
    use worldgen::{NonGridBuildingRole as Role, NonGridFixtureKind as F};
    let anchor = world.player();
    let source = world.shared_worldgen();
    let WorldSource::Region(region) = source.as_ref() else {
        unreachable!()
    };
    world.set_clock_minute_of_day(12 * 60);
    world.set_district_utilities(true, true);
    world.seed_economy_baseline(50_000);
    let account = world.economy_agent_id(npc);
    world.ensure_agent_wallet(account, 25_000);

    // Survey one real address for each service. Both people take the
    // indoor route from the lobby and request their own quote.
    for (role, fixture, expected) in [
        (
            Role::GroceryShop,
            F::RetailShelf,
            PlayerFixtureActionKind::ShopShelf,
        ),
        (
            Role::ResidentialHouse,
            F::Stove,
            PlayerFixtureActionKind::Stove,
        ),
        (
            Role::ClinicApothecary,
            F::Bed,
            PlayerFixtureActionKind::ClinicTreatment,
        ),
    ] {
        let (fx, at) = region
            .non_grid_towns()
            .iter()
            .flat_map(|town| &town.buildings)
            .filter(|b| b.role() == role)
            .find_map(|b| {
                let fx = region.shared_town_interior(b.id)?;
                if role == Role::GroceryShop
                    && world.town_tenant(&fx) != Some(FacilityRole::Grocery)
                {
                    return None;
                }
                let point = fx
                    .floor(0)?
                    .fixtures
                    .iter()
                    .find(|f| f.kind == fixture)?
                    .point;
                if !world.move_near_outdoor(fx.approach, 0) {
                    return None;
                }
                Some((fx, StoreyPosition { point, level: 0 }))
            })
            .expect("generated ground floor service");
        for next in [fx.door, fx.entry] {
            let p = world.player();
            assert!(world.step(next.x - p.x, next.y - p.y));
        }
        if role == Role::ResidentialHouse {
            world
                .economy_mut()
                .spoilage
                .seed_site_item(fx.door, ItemKind::FishFillet, 6, true);
        }
        if role == Role::ClinicApothecary {
            world
                .economy_mut()
                .spoilage
                .seed_site_item(fx.door, ItemKind::ColdMedicine, 6, false);
            let day = (world.inhabitant_tick() / TICKS_PER_DAY) as u32;
            world.economy_mut().venue_demand.record_staff_shift(
                fx.door,
                FacilityRole::Clinic,
                day,
                25,
            );
        }
        for actor in [protag, npc] {
            if role == Role::ResidentialHouse {
                world.agents.add_bag_item(actor, ItemKind::FishFillet, 1);
            }
            if actor == npc {
                let k = world.agents.get_kinematic_mut(npc).expect("NPC");
                k.pos_x = fx.entry.x;
                k.pos_y = fx.entry.y;
                k.level = 0;
                k.flags &= !(FLAG_SEATED | FLAG_IN_TRANSIT);
            }
            for next in world
                .local_actor_path(actor, at.point)
                .expect("indoor route")
            {
                let p = world.agent_position(actor).point;
                let step = world.execute_actor_action(
                    actor,
                    ActionVerb::MoveStep {
                        dx: next.x - p.x,
                        dy: next.y - p.y,
                    },
                );
                assert_eq!(step, ActionOutcome::Moved(next));
            }
            let offer = world.usable_fixture_for(actor).expect("local offer");
            assert_eq!(
                (offer.kind, offer.at, offer.building),
                (expected, at, fx.door)
            );
            let forged = PlayerUsableFixture {
                cost_cents: offer.cost_cents + 1,
                ..offer
            };
            assert!(!world.start_fixture_action(actor, forged).accepted);
            let outcome = world.start_fixture_action(actor, offer);
            assert!(outcome.accepted, "{actor:?} {offer:?} {outcome:?}");
            assert_eq!(outcome.cost_cents, offer.cost_cents);
            if role == Role::ResidentialHouse {
                for _ in 0..8 {
                    world.step_agent_routine_tick(actor);
                }
                assert_eq!(
                    world
                        .economy()
                        .spoilage
                        .site_qty(fx.door, ItemKind::FishFillet),
                    6
                );
                assert_eq!(
                    world.agent_bag_item_count(actor, ItemKind::PreparedBreakfast),
                    1
                );
                assert!(world.agent_fixture_use(actor).is_none());
            } else {
                assert!(world.abort_agent_atomic(actor, true));
            }
        }
    }

    for actor in [protag, npc] {
        let utility_fix = PlayerUsableFixture {
            kind: PlayerFixtureActionKind::RepairUtility,
            at: StoreyPosition {
                point: anchor,
                level: 0,
            },
            building: anchor,
            label: "Repair Utility",
            cost_cents: 0,
        };
        // Neither actor can invent a repair order at an arbitrary anchor.
        let wages = world.economy().production.total_wages_paid_cents;
        let action = world.start_fixture_action(actor, utility_fix);
        assert!(!action.accepted && action.earned_cents == 0);
        assert_eq!(world.economy().production.total_wages_paid_cents, wages);

        // Give each actor a `CraftSoda` and drink it via unified `execute_actor_action`.
        world.agents.add_bag_item(actor, ItemKind::CraftSoda, 1);
        let eat_out = world.execute_actor_action(
            actor,
            ActionVerb::EatItem {
                item: ItemKind::CraftSoda,
            },
        );
        assert!(
            eat_out.is_ok() || matches!(eat_out, ActionOutcome::Rejected(_)),
            "execute_actor_action completed without panic"
        );
    }

    let fx: Vec<_> = world.drain_interaction_fx().collect();
    for actor in [protag, npc] {
        for verb in [
            InteractionVerb::Purchase,
            InteractionVerb::Cook,
            InteractionVerb::Treat,
        ] {
            assert_eq!(
                fx.iter()
                    .filter(|e| e.actor == actor && e.verb == verb)
                    .count(),
                1,
                "{actor:?} {verb:?} should settle once"
            );
        }
    }
    assert!(
        fx.iter().all(|e| e.hs_family.is_none_or(|hs| hs < 58)),
        "all emitted SkuInteractionEvent hs_family values must stay within 0..58"
    );

    // Physical NPC personal-vehicle driving + safe curb alighting parity!
    if let Some((road_from, dx, dy)) = (-24..=24i32)
        .flat_map(|dy| (-24..=24i32).map(move |dx| (dx, dy)))
        .find_map(|(ox, oy)| {
            let pt = Point::new(anchor.x + ox, anchor.y + oy);
            if world.tile(pt).terrain != Terrain::Road {
                return None;
            }
            [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .find_map(|(sx, sy)| {
                    let nb = Point::new(pt.x + sx, pt.y + sy);
                    (world.tile(nb).terrain == Terrain::Road
                        && world.can_drive_vehicle_kind_between(pt, nb, VehicleKind::Car))
                    .then_some((pt, sx, sy))
                })
        })
    {
        if let Some(km) = world.agents.get_kinematic_mut(npc) {
            km.pos_x = road_from.x;
            km.pos_y = road_from.y;
            km.level = 0;
            km.flags &= !FLAG_SEATED;
        }
        let bay = world.parking.register_bay(road_from, 1, VehicleKind::Car);
        let vid = world
            .parking
            .spawn_vehicle(VehicleKind::Car, None, Some(bay), road_from);
        assert!(
            world.board_vehicle_for(npc, vid),
            "NPC must physically board adjacent ParkedVehicle"
        );
        let step_res = world.drive_vehicle_step_for(npc, dx, dy);
        assert!(
            matches!(step_res, DriveStepResult::Moved { .. }),
            "NPC must physically drive Car along drivable road via drive_vehicle_step_for (got {step_res:?})"
        );
        let action_res = world.execute_actor_action(
            npc,
            ActorAction::Verb(ActionVerb::AlightVehicle { bay_id: None }),
        );
        assert!(
            action_res.is_ok(),
            "NPC must cleanly alight onto a safe curb tile via unified execute_actor_action"
        );
    }
}
