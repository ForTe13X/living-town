use crate::{
    ActionResult, AirportAction, AirportTrip, AirportTripPhase, BusAction, MAX_INTERACTIVE_TICKS,
    PlayerActivity, Sandbox, SaveError, TrainAction, WORLD_LIMIT, WORLD_TICK, WorldSource,
    hospital_lift::LiftAction,
    inhabitants::LifeGuard,
    stock::{ItemKind, ItemStack, Process, StockContainer},
    television::TelevisionControl,
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};
use worldgen::{
    Point, PropRole, RoomKind,
    furnishing::{
        activity::{ActivityKind, ActivityRole, activity_groups},
        domestic::DomesticRole,
    },
    regional::{RegionalWorld, SiteKind, WorksDistrictKind},
    storeys::StoreyPosition,
};

fn shared_region() -> Arc<WorldSource> {
    static REGION: OnceLock<Arc<WorldSource>> = OnceLock::new();
    REGION
        .get_or_init(|| {
            Arc::new(WorldSource::Region(Box::new(
                RegionalWorld::new(42).expect("seed 42 region"),
            )))
        })
        .clone()
}

fn fresh_region() -> Sandbox {
    Sandbox::from_shared_source(shared_region())
}

#[test]
fn p0_1_activity_matrix_custody_and_multi_occupation_rejection() {
    let source = shared_region();
    let WorldSource::Region(region) = source.as_ref() else {
        unreachable!();
    };

    // Locate one valid real instance of each of the 11 non-Free occupations + CheckedIn/Arrived airport states.
    let mut checkpoints: Vec<(&str, String)> = Vec::new();

    // 1. BedRest (domestic bed in spawn house/apartment)
    let bed_save = {
        let mut w = fresh_region();
        let (stand, bed_point) = region
            .find_site(region.spawn(), SiteKind::Home, 512, |b| {
                b.domestic_rooms(1)
                    .iter()
                    .flat_map(|r| &r.fixtures)
                    .find(|f| f.role == DomesticRole::Bed && f.footprint == [f.point])
                    .and_then(|f| {
                        Some((
                            StoreyPosition {
                                point: *f.working.first()?,
                                level: 1,
                            },
                            f.point,
                        ))
                    })
            })
            .expect("domestic bed");
        assert!(w.restore_position(stand));
        assert!(w.rest_on_bed(bed_point));
        assert!(matches!(w.activity(), PlayerActivity::BedRest(_)));
        w.to_json().unwrap()
    };
    checkpoints.push(("bed_rest", bed_save));

    // 2. HomeActivity
    let home_save = {
        let mut w = fresh_region();
        let home_id = Point::new(63027, -212303);
        let b = region
            .buildings_in_chunk(home_id.chunk())
            .into_iter()
            .find(|b| b.id == home_id)
            .expect("known study home on seed 42");
        let (approach, chair) = activity_groups(&b, 1)
            .find_map(|g| {
                (g.kind == ActivityKind::Study).then(|| {
                    g.fixtures
                        .iter()
                        .find(|f| f.role == ActivityRole::DeskChair)
                        .map(|f| {
                            (
                                StoreyPosition {
                                    point: f.approach,
                                    level: 1,
                                },
                                StoreyPosition {
                                    point: f.point,
                                    level: 1,
                                },
                            )
                        })
                })?
            })
            .expect("study desk chair");
        assert!(w.restore_position(approach));
        let _ = w.use_home_activity(chair, None);
        assert!(matches!(w.activity(), PlayerActivity::HomeActivity(_)));
        w.to_json().unwrap()
    };
    checkpoints.push(("home_activity", home_save));

    // 3. CarryingStretcher
    let stretcher_save = {
        let mut w = fresh_region();
        let campus = &region.medical_campuses()[0];
        let transfer = campus
            .emergency
            .as_ref()
            .unwrap()
            .transfer
            .as_ref()
            .unwrap();
        assert!(w.restore_position(StoreyPosition {
            point: transfer.start_control,
            level: 0,
        }));
        assert!(w.take_stretcher(campus.entrance));
        assert_eq!(
            w.activity(),
            PlayerActivity::CarryingStretcher(campus.entrance)
        );
        w.to_json().unwrap()
    };
    checkpoints.push(("stretcher_edits", stretcher_save));

    // 4. HospitalLift
    let hospital_lift_save = {
        let mut w = fresh_region();
        let (hospital, landing) = region
            .medical_campuses()
            .iter()
            .find_map(|c| {
                let lift = region.hospital_lift(c.entrance)?;
                Some((c.entrance, lift.landing(0)?.landing))
            })
            .expect("hospital lift");
        assert!(w.restore_position(StoreyPosition {
            point: landing,
            level: 0,
        }));
        assert!(w.operate_hospital_lift(LiftAction::Call));
        w.advance_time(WORLD_TICK);
        assert!(w.operate_hospital_lift(LiftAction::Board));
        assert_eq!(w.activity(), PlayerActivity::HospitalLift(hospital));
        w.to_json().unwrap()
    };
    checkpoints.push(("hospital_lifts", hospital_lift_save));

    // 5. SubwayLift
    let subway_lift_save = {
        let mut w = fresh_region();
        let station = region.subway_stations().next().expect("subway station");
        let landing = station.lift.stop(0).unwrap().landing;
        assert!(w.restore_position(landing));
        assert!(w.operate_subway_lift(LiftAction::Call));
        w.advance_time(WORLD_TICK);
        assert!(w.operate_subway_lift(LiftAction::Board));
        assert_eq!(w.activity(), PlayerActivity::SubwayLift(station.id));
        w.to_json().unwrap()
    };
    checkpoints.push(("subway_lifts", subway_lift_save));

    // 6. Escalator
    let escalator_save = {
        let mut w = fresh_region();
        let layout = region
            .find_site(region.spawn(), SiteKind::Hotel, 4096, |b| {
                region.hotel_building_at(b.id)?.escalator()
            })
            .expect("hotel escalator on seed 42");
        assert!(w.restore_position(layout.lower));
        assert!(w.board_hotel_escalator());
        assert!(matches!(w.activity(), PlayerActivity::Escalator(_)));
        w.to_json().unwrap()
    };
    checkpoints.push(("escalator_ride", escalator_save));

    // 7. Bus
    let bus_save = {
        let mut w = fresh_region();
        let bus = region.bus_loops().next().expect("bus loop");
        assert!(w.restore_position(StoreyPosition {
            point: bus.stops[0].boarding,
            level: 0,
        }));
        assert_eq!(w.board_bus(bus.id), BusAction::Boarded);
        assert!(matches!(w.activity(), PlayerActivity::Bus(_)));
        w.to_json().unwrap()
    };
    checkpoints.push(("transit", bus_save));

    // 8. Train
    let train_save = {
        let mut w = fresh_region();
        let line = region.subway_rail_lines().next().expect("rail line");
        let contact = region.subway_rail_stop(line.stops[0].station).unwrap();
        assert!(w.restore_position(contact.boarding));
        assert_eq!(w.board_train(line.id), TrainAction::Boarded);
        assert!(matches!(w.activity(), PlayerActivity::Train(_)));
        w.to_json().unwrap()
    };
    checkpoints.push(("train_ride", train_save));

    // 9. AirportLink
    let link_save = {
        let mut w = fresh_region();
        let link = region.airport_links().next().expect("airport link");
        assert!(w.restore_position(StoreyPosition {
            point: link.stops[0].boarding,
            level: 0,
        }));
        assert_eq!(w.board_airport_link(link.id), BusAction::Boarded);
        assert!(matches!(w.activity(), PlayerActivity::AirportLink(_)));
        w.to_json().unwrap()
    };
    checkpoints.push(("airport_link", link_save));

    // 10. AirportCoach
    let coach_save = {
        let mut w = fresh_region();
        let coach = region
            .airport_coach_circuits()
            .find(|c| c.town_traffic_mm == [0, 0] || c.town_refuge_stops.contains(&true))
            .expect("airport coach");
        assert!(w.restore_position(StoreyPosition {
            point: coach.stops[1].boarding,
            level: 0,
        }));
        assert_eq!(w.board_airport_coach(coach.airport), BusAction::Boarded);
        assert!(matches!(w.activity(), PlayerActivity::AirportCoach(_)));
        w.to_json().unwrap()
    };
    checkpoints.push(("airport_coach", coach_save));

    // 11. Flying + CheckedIn / Arrived airport custody checks
    let flying_save = {
        let mut w = fresh_region();
        let terminal = &region.airports()[0];
        assert!(w.restore_position(StoreyPosition {
            point: terminal.check_in.stand,
            level: 0,
        }));
        assert_eq!(w.airport_check_in(), AirportAction::CheckedIn);
        // CheckedIn leaves PlayerActivity::Free so player can walk and ride ground transit!
        assert_eq!(w.activity(), PlayerActivity::Free);
        assert!(!w.flying());
        assert!(matches!(
            w.airport_trip(),
            Some(AirportTrip {
                phase: AirportTripPhase::CheckedIn,
                ..
            })
        ));
        let checked_in_json = w.to_json().unwrap();
        let mut checked_in_loaded = w.restore_json(&checked_in_json).unwrap();
        assert_eq!(checked_in_loaded.activity(), PlayerActivity::Free);
        assert!(checked_in_loaded.restore_position(StoreyPosition {
            point: terminal.gate.stand,
            level: 0,
        }));
        assert_eq!(
            checked_in_loaded.board_airport_flight(),
            AirportAction::Boarded
        );
        assert_eq!(checked_in_loaded.activity(), PlayerActivity::Flying);
        assert!(checked_in_loaded.flying());
        let flying_json = checked_in_loaded.to_json().unwrap();

        // Advance to arrival & verify Arrived phase restores PlayerActivity::Free while preserving bag custody.
        let ticks = checked_in_loaded.airport_ticks_to_arrival().unwrap();
        checked_in_loaded.advance_time(WORLD_TICK * u32::try_from(ticks).unwrap());
        assert_eq!(
            checked_in_loaded.arrive_airport_flight(),
            AirportAction::Arrived
        );
        assert_eq!(checked_in_loaded.activity(), PlayerActivity::Free);
        assert!(!checked_in_loaded.flying());
        assert!(matches!(
            checked_in_loaded.airport_trip(),
            Some(AirportTrip {
                phase: AirportTripPhase::Arrived { .. },
                ..
            })
        ));
        let arrived_json = checked_in_loaded.to_json().unwrap();
        let arrived_loaded = checked_in_loaded.restore_json(&arrived_json).unwrap();
        assert_eq!(arrived_loaded.activity(), PlayerActivity::Free);
        assert_eq!(
            arrived_loaded.airport_trip(),
            checked_in_loaded.airport_trip()
        );

        flying_json
    };
    checkpoints.push(("airport_trip", flying_save));

    // Verify the (action_a, action_b) matrix across all 12 occupation states (Free + 11 non-Free).
    let base = fresh_region();
    let bus_id = region.bus_loops().next().unwrap().id;
    let train_id = region.subway_rail_lines().next().unwrap().id;
    let link_id = region.airport_links().next().unwrap().id;
    let coach_id = region
        .airport_coach_circuits()
        .find(|c| c.town_traffic_mm == [0, 0] || c.town_refuge_stops.contains(&true))
        .unwrap()
        .airport;
    let hospital_id = region.medical_campuses()[0].entrance;

    // Free state sanity:
    assert!(base.activity().is_free());
    assert!(base.activity().can_step());
    assert!(base.activity().can_interact_with_world());

    for (name, save_json) in &checkpoints {
        let mut w = base.restore_json(save_json).unwrap();
        let before = w.activity();
        assert!(!before.is_free(), "{name} should not be Free");

        let pos = StoreyPosition {
            point: w.player(),
            level: w.player_level(),
        };
        assert!(!w.rest_on_bed(w.player()), "{name} blocked rest_on_bed");
        assert_eq!(w.activity(), before);
        assert!(
            matches!(
                w.use_home_activity(pos, None),
                crate::home_activity::HomeActivityResult::OutOfReach
                    | crate::home_activity::HomeActivityResult::AlreadyUsing
            ),
            "{name} blocked use_home_activity"
        );
        assert_eq!(w.activity(), before);
        assert!(
            !w.take_stretcher(hospital_id),
            "{name} blocked take_stretcher"
        );
        assert!(
            !w.operate_hospital_lift(LiftAction::Board),
            "{name} blocked hospital lift board"
        );
        assert!(
            !w.operate_subway_lift(LiftAction::Board),
            "{name} blocked subway lift board"
        );
        assert!(
            !w.board_hotel_escalator(),
            "{name} blocked board_hotel_escalator"
        );
        assert_ne!(
            w.board_bus(bus_id),
            BusAction::Boarded,
            "{name} blocked board_bus"
        );
        assert_ne!(
            w.board_train(train_id),
            TrainAction::Boarded,
            "{name} blocked board_train"
        );
        assert_ne!(
            w.board_airport_link(link_id),
            BusAction::Boarded,
            "{name} blocked board_airport_link"
        );
        assert_ne!(
            w.board_airport_coach(coach_id),
            BusAction::Boarded,
            "{name} blocked board_airport_coach"
        );
        assert_ne!(
            w.board_airport_flight(),
            AirportAction::Boarded,
            "{name} blocked board_airport_flight"
        );
        assert_ne!(
            w.airport_check_in(),
            AirportAction::CheckedIn,
            "{name} blocked airport_check_in"
        );
        assert_ne!(
            w.claim_airport_bag(),
            AirportAction::Claimed,
            "{name} blocked claim_airport_bag"
        );
        assert!(
            !w.take_item(pos, ItemKind::Bread),
            "{name} blocked take_item"
        );
        assert!(!w.put_item(pos, ItemKind::Bread), "{name} blocked put_item");
        assert!(!w.operate_pottery(pos), "{name} blocked operate_pottery");
        assert!(!w.cancel_pottery(pos), "{name} blocked cancel_pottery");
        assert!(
            w.toggle_nearby_curtain().is_none(),
            "{name} blocked toggle_nearby_curtain"
        );
        assert!(
            w.toggle_upper_curtain_at(w.player()).is_none(),
            "{name} blocked toggle_upper_curtain_at"
        );
        assert!(
            w.toggle_door_lock(w.player()).is_none(),
            "{name} blocked toggle_door_lock"
        );
        assert!(
            w.harvest_nearby().is_none(),
            "{name} blocked harvest_nearby"
        );
        assert!(
            !w.offer_meal(1, ItemKind::Bread),
            "{name} blocked offer_meal"
        );
        assert!(!w.request_bank_service(), "{name} blocked bank request");
        assert!(!w.collect_bank_service(), "{name} blocked bank collect");
        assert!(!w.lift_plant(pos), "{name} blocked lift_plant");
        assert!(!w.place_plant(pos), "{name} blocked place_plant");
        assert!(
            w.control_television(TelevisionControl::Power).is_none(),
            "{name} blocked control_television"
        );
        if !before.can_interact_with_world() {
            assert_eq!(w.interact(w.player()), ActionResult::OutOfReach);
            assert!(!w.use_stairs(true));
        }
        assert_eq!(w.activity(), before, "{name} activity mutated unexpectedly");
    }

    // Conflicting multi-occupation legacy JSON rejection across all pairs.
    for i in 0..checkpoints.len() {
        for j in (i + 1)..checkpoints.len() {
            let (key_a, json_a) = &checkpoints[i];
            let (key_b, json_b) = &checkpoints[j];
            let mut merged: Value = serde_json::from_str(json_a).unwrap();
            let val_b: Value = serde_json::from_str(json_b).unwrap();
            merged[key_b] = val_b[key_b].clone();
            assert!(
                base.restore_json(&merged.to_string()).is_err(),
                "conflicting multi-occupation ({key_a}, {key_b}) must be rejected"
            );
        }
    }
}

#[test]
fn p0_2_stock_persistence_recipes_and_held_capacity() {
    let base = fresh_region();
    // Fresh v215 save omits "stock" because default_recipe is ClinicalStores.
    let fresh_json = base.to_json().unwrap();
    assert!(!fresh_json.contains("\"stock\""));
    let restored = base.restore_json(&fresh_json).unwrap();
    assert_eq!(restored.to_json().unwrap(), fresh_json);

    // Reject recipe: "departments" on regional v43..=v215 saves.
    let mut dept_regional: Value = serde_json::from_str(&fresh_json).unwrap();
    dept_regional["stock"] = json!({"recipe": "departments", "meals": 0});
    assert!(matches!(
        base.restore_json(&dept_regional.to_string()),
        Err(SaveError::InvalidStock)
    ));

    // Expedition still accepts recipe: "departments" and persists all 8 previously omitted fields.
    let mut exp = Sandbox::new(42);
    exp.stock.production.insert(Process::Wind, 1);
    let exp_json = exp.to_json().unwrap();
    assert!(exp_json.contains("\"production\""));
    let mut dept_exp: Value = serde_json::from_str(&exp_json).unwrap();
    dept_exp["stock"] = json!({"recipe": "departments", "meals": 0});
    assert!(exp.restore_json(&dept_exp.to_string()).is_ok());

    // Reject pottery on older (non-ClinicalStores) recipes.
    let mut bad_pottery: Value = serde_json::from_str(&fresh_json).unwrap();
    bad_pottery["stock"] = json!({
        "recipe": "farm_supply",
        "meals": 0,
        "pottery": [{"building": {"x": 0, "y": 0}, "formed": 1, "fired": 0, "batches": []}]
    });
    assert!(matches!(
        base.restore_json(&bad_pottery.to_string()),
        Err(SaveError::InvalidStock)
    ));

    // Reject held > bin.capacity() on an unmodified fixture (machine_shops in_transit with quantity > 4).
    let WorldSource::Region(region) = base.worldgen() else {
        unreachable!();
    };
    if let Some(link) = region.machine_shop_freights().next() {
        let duration = 16 + u64::from(link.route_metres).div_ceil(8);
        let mut stepped = fresh_region();
        stepped.advance_time(WORLD_TICK);
        let forged = stepped.to_json().unwrap();
        let mut v: Value = serde_json::from_str(&forged).unwrap();
        v["stock"]["machine_shops"] = json!([{
            "shop": link.shop,
            "opened": 1,
            "in_transit": {
                "origin": link.warehouse,
                "rack": {"point": link.raw_stock, "level": 0},
                "customer": link.shop,
                "receiver": {"point": link.receiving, "level": 0},
                "item": "steel_stock",
                "quantity": 10,
                "departed": 1,
                "due": 1 + duration
            },
            "received": []
        }]);
        assert!(matches!(
            base.restore_json(&v.to_string()),
            Err(SaveError::InvalidStock)
        ));
    }
}

#[test]
fn p0_3_doors_stock_time_lifeguard_and_r3_safety() {
    // 1. Multi-leaf bay obstruction across all leaves.
    let mut world = Sandbox::new_region(170219).expect("seed 170219 region");
    let bay = {
        let WorldSource::Region(region) = world.worldgen() else {
            unreachable!();
        };
        let district = region
            .works_visit(WorksDistrictKind::ArterialBlock)
            .expect("arterial works district");
        district
            .tenants
            .iter()
            .find_map(|t| t.loading_bay().copied())
            .expect("multi-leaf works loading bay")
    };
    let non_anchor_leaf = bay
        .leaves
        .into_iter()
        .find(|&p| p != bay.anchor)
        .unwrap_or(bay.leaves[1]);
    world.opened_doors.insert(bay.anchor);
    world.set_resident_presence(
        StoreyPosition {
            point: non_anchor_leaf,
            level: 0,
        },
        true,
    );
    assert_eq!(
        world.toggle_door_at(
            StoreyPosition {
                point: bay.anchor,
                level: 0,
            },
            true
        ),
        ActionResult::DoorOccupied
    );
    world.set_resident_presence(
        StoreyPosition {
            point: non_anchor_leaf,
            level: 0,
        },
        false,
    );
    assert_eq!(
        world.toggle_door_at(
            StoreyPosition {
                point: bay.anchor,
                level: 0,
            },
            true
        ),
        ActionResult::DoorClosed
    );

    // 2. StockContainer::has_space() > 65535 stack sum & Stock::apply() saturating math.
    let container = StockContainer {
        at: StoreyPosition {
            point: Point::new(0, 0),
            level: 0,
        },
        room: RoomKind::Storage,
        role: PropRole::Shelf,
        facing: 0,
        stacks: vec![
            ItemStack {
                item: ItemKind::Bread,
                quantity: u16::MAX,
            },
            ItemStack {
                item: ItemKind::Apple,
                quantity: 1,
            },
        ],
        display_capacity: Some(24),
        weight_limit: None,
        wall_mounted: false,
    };
    assert!(!container.has_space());

    // Stock::apply() saturates when delta would exceed u16::MAX.
    let mut stock = crate::stock::Stock::default();
    let b = Point::new(0, 0);
    stock.changes.insert(
        (b, container.at),
        std::collections::BTreeMap::from([(ItemKind::Bread, 10)]),
    );
    let applied = stock.apply(b, container);
    assert_eq!(
        applied
            .stacks
            .iter()
            .find(|s| s.item == ItemKind::Bread)
            .unwrap()
            .quantity,
        u16::MAX
    );

    // 3. advance_time(Duration::from_secs(86_400)) & advance_time_budgeted bounded without hang.
    let mut t_world = Sandbox::new(42);
    let ran = t_world.advance_time_budgeted(Duration::from_secs(86_400), MAX_INTERACTIVE_TICKS);
    assert_eq!(ran, MAX_INTERACTIVE_TICKS);
    assert_eq!(t_world.inhabitant_tick(), MAX_INTERACTIVE_TICKS);
    t_world.advance_time(Duration::from_secs(86_400));
    assert!(t_world.inhabitant_tick() < 10_000);
    t_world.advance_time(Duration::MAX);
    assert!(t_world.inhabitant_tick() < 20_000);

    // 4. LifeGuard unwind restores self.life even on panic.
    let mut guard_world = Sandbox::new(42);
    guard_world.advance_time(WORLD_TICK * 5);
    assert_eq!(guard_world.inhabitant_tick(), 5);
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = LifeGuard::new(&mut guard_world);
        panic!("simulated panic during advance_inhabitants");
    }));
    assert!(panicked.is_err());
    assert_eq!(guard_world.inhabitant_tick(), 5);

    // 5. R3: NaN / Inf / out-of-bounds save rejection with Err(SaveError) and zero panics.
    let clean = Sandbox::new(42).to_json().unwrap();
    for bad_json in [
        clean.replace("\"player\": {", "\"player\": {\"bad\": NaN,"),
        clean.replace("0,", "Infinity,"),
    ] {
        assert!(matches!(
            Sandbox::from_json(&bad_json),
            Err(SaveError::Json(_))
        ));
    }
    let mut oob: Value = serde_json::from_str(&clean).unwrap();
    oob["player"] = json!({"x": WORLD_LIMIT + 1, "y": 0});
    assert!(matches!(
        Sandbox::from_json(&oob.to_string()),
        Err(SaveError::OutOfBounds(_))
    ));
}
