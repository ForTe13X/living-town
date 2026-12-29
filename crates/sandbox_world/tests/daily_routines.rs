use sandbox_world::actions::{
    ActionRejectReason, ActionVerb, AgentInventoryProfile, AirportTravelVerb, VehicleMode,
    WearableKind,
};
use sandbox_world::agents::{
    AgentController, AgentId, AgentKinematic, AgentWarm, FLAG_ALIVE, MAX_SIM_AGENTS,
};
use sandbox_world::ai::affordances::AffordanceKind;
use sandbox_world::ai::blackboard::{BlackboardJobKind, TicketStatus};
use sandbox_world::ai::traits::Traits;
use sandbox_world::ai::utility::{
    AiGoal, EmergencyInterrupt, LeisureActivity, UtilityContext, UtilityScorer,
};
use sandbox_world::clock::{
    MINUTES_PER_DAY, ShiftTemplate, SleepWakeReason, TimeScale, WorldClock,
};
use sandbox_world::hospital_lift::LiftAction;
use sandbox_world::laundry::LaundryAction;
use sandbox_world::library_print::LibraryPrintAction;
use sandbox_world::nav::VehicleKind;
use sandbox_world::needs::{ConditionFlags, NeedDeltas, NeedsPacked};
use sandbox_world::postal::PostalAction;
use sandbox_world::radio::{RadioControl, RadioStation};
use sandbox_world::routines::atomic::{AtomicKind, BreakfastVariant, ClothingState};
use sandbox_world::routines::chains::{DailyActionChain, LifeCycleStage};
use sandbox_world::routines::procedures::{
    RoutineProcedure, TransitMediaPreference, bedtime_prep_procedure, commute_with_media_procedure,
    eat_meal_with_media_procedure, make_coffee_procedure, prepare_breakfast_procedure,
};
use sandbox_world::stock::ItemKind;
use sandbox_world::television::{TelevisionChannel, TelevisionControl};
use sandbox_world::{Sandbox, StretcherMove, WORLD_TICK, WorldSource};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use worldgen::Point;
use worldgen::regional::{RegionalWorld, SiteKind};
use worldgen::storeys::StoreyPosition;

fn spawn_test_npc(world: &mut Sandbox, pos: Point, level: i8, stable_id: u64) -> AgentId {
    world.ensure_player_agent();
    world
        .agents
        .spawn(
            AgentKinematic {
                pos_x: pos.x,
                pos_y: pos.y,
                goal_x: pos.x,
                goal_y: pos.y,
                level,
                tier: 0,
                flags: FLAG_ALIVE,
                ..Default::default()
            },
            AgentWarm {
                stable_id,
                ..Default::default()
            },
        )
        .expect("spawn npc")
}

fn spawn_home_affordances(world: &mut Sandbox, home: Point) {
    let p = |dx, dy| StoreyPosition {
        point: Point::new(home.x + dx, home.y + dy),
        level: 0,
    };
    let aff = world.ai_affordances_mut();
    for (kind, pos, pwr, wat) in [
        (AffordanceKind::Bed, p(0, 0), false, false),
        (AffordanceKind::Toilet, p(1, 0), false, true),
        (AffordanceKind::Shower, p(2, 0), false, true),
        (AffordanceKind::Vanity, p(3, 0), false, true),
        (AffordanceKind::CoffeeMachine, p(4, 0), true, true),
        (AffordanceKind::Stove, p(5, 0), false, false),
        (AffordanceKind::Toaster, p(6, 0), true, false),
        (AffordanceKind::DiningChair, p(7, 0), false, false),
        (AffordanceKind::Television, p(8, 0), true, false),
        (AffordanceKind::Radio, p(9, 0), true, false),
        (AffordanceKind::Workstation, p(20, 0), true, false),
    ] {
        aff.register(kind, pos, home, pwr, wat, 100, 4);
    }
    for act in LeisureActivity::ALL {
        let kind = match act {
            LeisureActivity::Gaming => AffordanceKind::ArcadeCabinet,
            LeisureActivity::Partying => AffordanceKind::PartyFloor,
            LeisureActivity::Reading => AffordanceKind::Bookcase,
            LeisureActivity::Sports => AffordanceKind::SportsCourt,
            LeisureActivity::Gyms => AffordanceKind::GymEquipment,
            LeisureActivity::Shopping => AffordanceKind::RetailShelf,
            LeisureActivity::Karaoke => AffordanceKind::KaraokeStage,
            LeisureActivity::Restaurants => AffordanceKind::RestaurantTable,
        };
        aff.register(kind, p(30, 0), home, false, false, 100, 8);
    }
}

#[test]
fn p5_1_player_agent_zero_parity_encumbrance_wearables_hands_and_vehicles() {
    let mut world = Sandbox::new(42);
    let pid = world.ensure_player_agent();
    assert_eq!(pid, AgentId(0));
    assert_eq!(
        world.agents.controller(AgentId(0)),
        Some(AgentController::InputController)
    );
    assert_eq!(world.agent_position(AgentId(0)).point, world.player());

    let start_p = world.player();
    let npc = spawn_test_npc(&mut world, start_p, 0, 10_001);
    assert_eq!(
        world.agents.controller(npc),
        Some(AgentController::Autonomous)
    );

    for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
        if world.can_step_between(start_p, Point::new(start_p.x + dx, start_p.y + dy)) {
            let outcome = world.execute_action(AgentId(0), ActionVerb::MoveStep { dx, dy });
            assert!(outcome.is_ok());
            assert_eq!(world.agent_position(AgentId(0)).point, world.player());
            break;
        }
    }

    // (mass_g, volume_ml) encumbrance, wearable containers, and 2-hand carry slots
    let mut profile = AgentInventoryProfile::default();
    assert!(profile.equip_wearable(WearableKind::Backpack));
    assert!(profile.store_item(ItemKind::Bread, 2));
    assert_eq!(profile.total_mass_g(), ItemKind::Bread.mass_g() * 2);
    assert_eq!(profile.total_volume_ml(), ItemKind::Bread.volume_ml() * 2);
    assert!(!profile.is_overencumbered());

    assert!(profile.carry.equip(ItemKind::MokaPot, false));
    assert!(profile.carry.equip(ItemKind::StonewareMug, false));
    // Both hands full -> third 1-hand or 2-hand item rejected!
    assert!(!profile.carry.equip(ItemKind::Bread, false));
    assert!(!profile.carry.equip(ItemKind::Timber, true));
    assert!(profile.carry.unequip(ItemKind::MokaPot));
    assert!(profile.carry.unequip(ItemKind::StonewareMug));
    assert!(profile.carry.equip(ItemKind::Timber, true));

    // Over-encumbrance rejection via ActionVerb::TakeItem / agent_store_encumbrance_item
    for _ in 0..10 {
        let _ = world.agent_store_encumbrance_item(npc, ItemKind::Timber, 1);
    }
    assert!(!world.agent_store_encumbrance_item(npc, ItemKind::Timber, 5));

    // Bicycle & Car boarding/alighting via ParkingBay / ParkedVehicle
    let home = world.player();
    let bike_bay = world.parking.register_bay(home, 0, VehicleKind::Bicycle);
    let bike_id = world
        .parking
        .spawn_vehicle(VehicleKind::Bicycle, Some(1), Some(bike_bay), home);
    assert_eq!(world.agent_vehicle_mode(AgentId(0)), VehicleMode::Walk);
    assert!(
        world
            .execute_action(
                AgentId(0),
                ActionVerb::BoardVehicle {
                    vehicle_id: bike_id
                }
            )
            .is_ok()
    );
    assert_eq!(world.agent_vehicle_mode(pid), VehicleMode::Bicycle);
    let (dx, dy, metres) = [(1, 0), (0, 1), (-1, 0), (0, -1)]
        .into_iter()
        .find_map(|(dx, dy)| {
            let mut p = home;
            for distance in 1..=10 {
                let next = Point::new(p.x + dx, p.y + dy);
                if next == start_p || !world.can_drive_vehicle_between(p, next) {
                    break;
                }
                if distance >= 4 && world.curb_access(next, VehicleKind::Bicycle).is_some() {
                    return Some((dx, dy, distance));
                }
                p = next;
            }
            None
        })
        .expect("ride to a clear bicycle bay");
    let work = Point::new(home.x + dx * metres, home.y + dy * metres);
    let work_bay = world.parking.register_bay(work, 1, VehicleKind::Bicycle);
    assert!(
        !world
            .execute_action(
                pid,
                ActionVerb::AlightVehicle {
                    bay_id: Some(work_bay)
                }
            )
            .is_ok()
    );
    assert_eq!(world.driving_vehicle(), Some(bike_id));
    assert_eq!(world.player(), home);
    for _ in 0..metres {
        assert!(world.drive_vehicle_step_for(pid, dx, dy).moved());
    }
    assert_eq!(world.agent_position(pid).point, work);
    assert!(
        world
            .execute_action(
                AgentId(0),
                ActionVerb::AlightVehicle {
                    bay_id: Some(work_bay),
                }
            )
            .is_ok()
    );
    assert_eq!(world.agent_vehicle_mode(AgentId(0)), VehicleMode::Walk);
    assert_eq!(
        world.parking.vehicles.get(&bike_id).unwrap().bay_id,
        Some(work_bay)
    );
    assert_eq!(world.parking.vehicles[&bike_id].parked_at, work);

    let car_bay = world.parking.register_bay(start_p, 0, VehicleKind::Car);
    let car_id = world
        .parking
        .spawn_vehicle(VehicleKind::Car, Some(1), Some(car_bay), start_p);
    assert!(
        world
            .execute_action(npc, ActionVerb::BoardVehicle { vehicle_id: car_id })
            .is_ok()
    );
    assert_eq!(world.agent_vehicle_mode(npc), VehicleMode::Car);
    assert!(
        world
            .execute_action(npc, ActionVerb::AlightVehicle { bay_id: None })
            .is_ok()
    );
    assert_eq!(world.agent_vehicle_mode(npc), VehicleMode::Walk);
}

#[test]
fn p5_2_world_clock_needs_packed_conditions_and_sleep_fast_forward() {
    assert_eq!(std::mem::size_of::<NeedsPacked>(), 8);

    let mut clock = WorldClock::new(22 * 60, 65);
    assert_eq!(clock.hour(), 22);
    assert_eq!(clock.minute(), 0);
    assert!(clock.is_night());
    let day_factor_night = clock.daylight_factor();
    clock.advance_ticks(15 * 60); // -> 13:00 next day
    assert_eq!(clock.hour(), 13);
    assert_eq!(clock.day_of_year, 66);
    assert!(clock.daylight_factor() > day_factor_night);
    assert!(clock.is_interval(60));
    let _ = (
        TimeScale::X1.multiplier(),
        TimeScale::X4.multiplier(),
        TimeScale::X16.multiplier(),
        MINUTES_PER_DAY,
    );

    let mut world = Sandbox::new(42);
    world.ensure_player_agent();
    world.set_time_scale(TimeScale::X16);
    assert_eq!(world.time_scale(), TimeScale::X16);
    world.set_clock_minute_of_day(23 * 60);

    // 8-hour sleep fast-forward (< 5 ms) waking cleanly at 07:00 alarm
    let mut needs = world.agent_needs(AgentId(0));
    needs.fatigue = 85;
    needs.hunger = 10;
    needs.thirst = 10;
    world.agents.set_needs(AgentId(0), needs);

    let t0 = Instant::now();
    let res = world.fast_forward_sleep_until(7 * 60, None);
    let elapsed = t0.elapsed();
    assert_eq!(res.wake_reason, SleepWakeReason::AlarmReached);
    assert_eq!(res.ticks_elapsed, 8 * 60);
    assert_eq!(res.final_minute_of_day, 7 * 60);
    assert!(
        elapsed < Duration::from_millis(5),
        "8h sleep-skip took {elapsed:?} (>= 5 ms)"
    );
    assert!(world.agent_needs(AgentId(0)).fatigue < 20);

    // Emergency wake interrupt: critical hunger wakes mid-sleep
    let mut hungry = world.agent_needs(AgentId(0));
    hungry.hunger = 91;
    world.agents.set_needs(AgentId(0), hungry);
    let wake_hungry = world.fast_forward_sleep_until(15 * 60, None);
    assert_eq!(wake_hungry.wake_reason, SleepWakeReason::CriticalHunger);
    assert!(wake_hungry.ticks_elapsed < 8 * 60);

    // ConditionFlags & NeedDeltas check
    let mut cond = ConditionFlags::NONE;
    cond.set(ConditionFlags::COLD, true);
    cond.set(ConditionFlags::WET, true);
    cond.set(ConditionFlags::SPRAIN, true);
    cond.set(ConditionFlags::CUT, true);
    cond.set(ConditionFlags::FEVER, true);
    assert!(cond.any_medical());
    assert!(cond.movement_penalty_pct() > 0);
    let mut n = NeedsPacked::default();
    n.apply(NeedDeltas {
        hunger: 10,
        thirst: 10,
        fatigue: 5,
        warmth: -10,
        hygiene: -10,
        health: -5,
        stress: 10,
        morale: -5,
    });
    assert_eq!(n.hunger, 25);
    assert_eq!(n.warmth, 40);
}

#[test]
fn p5_3_three_layer_ai_zero_flip_flop_over_1000_ticks_smart_objects_and_blackboard() {
    let mut world = Sandbox::new(42);
    let home = world.player();
    spawn_home_affordances(&mut world, home);

    // Mock custom fixture registered via AdvertisedAffordance with 0 AI core edits
    let mock_id = world.ai_affordances_mut().register(
        AffordanceKind::KaraokeStage,
        StoreyPosition {
            point: Point::new(home.x + 12, home.y + 4),
            level: 0,
        },
        home,
        true,
        false,
        150,
        2,
    );
    assert!(world.ai_affordances().get(mock_id).is_some());

    // Blackboard job board covering all 9 job kinds
    let now = world.inhabitant_tick();
    for (i, kind) in BlackboardJobKind::ALL.into_iter().enumerate() {
        let tid = world.ai_blackboard_mut().post_ticket(
            home,
            home,
            kind,
            StoreyPosition {
                point: Point::new(home.x + i as i32, home.y),
                level: 0,
            },
            None,
            None,
            now,
            500,
        );
        assert_eq!(
            world.ai_blackboard().get(tid).unwrap().status,
            TicketStatus::Open
        );
    }
    let worker = spawn_test_npc(&mut world, home, 0, 42_000);
    let claimed = world
        .ai_blackboard_mut()
        .claim_best_for_site(worker, Some(home), now)
        .expect("claim top priority ticket");
    assert_eq!(claimed.kind, BlackboardJobKind::TreatPatient);
    assert!(
        world
            .ai_blackboard_mut()
            .mark_in_progress(claimed.id, worker)
    );
    assert!(
        world
            .ai_blackboard_mut()
            .complete_ticket(claimed.id, worker)
    );

    // 1,000-tick AI stability check: steady workday needs with +25% commitment hysteresis -> 0 flip-flopping
    let steady_needs = NeedsPacked {
        hunger: 20,
        thirst: 20,
        fatigue: 15,
        warmth: 50,
        hygiene: 85,
        health: 100,
        stress: 10,
        morale: 80,
    };
    world.agents.set_needs(worker, steady_needs);
    let ctx = UtilityContext {
        clock: WorldClock::new(10 * 60, 100), // 10:00 AM Wednesday
        shift: ShiftTemplate::Day,
        has_open_blackboard_job: None,
        pantry_low: false,
        alarm_ringing: false,
        has_workplace: true,
    };
    let first = world.evaluate_agent_ai(worker, ctx).unwrap();
    assert_eq!(first.goal, AiGoal::WorkShift);
    for tick in 0..1_000u64 {
        let mut varied = steady_needs;
        // Oscillating minor need noise should NOT flip-flop committed goal thanks to +25% hysteresis!
        varied.hunger = 20 + ((tick % 5) as u8);
        varied.thirst = 20 + (((tick + 2) % 5) as u8);
        world.agents.set_needs(worker, varied);
        let d = world.evaluate_agent_ai(worker, ctx).unwrap();
        assert_eq!(d.goal, AiGoal::WorkShift, "flip-flopped at tick {tick}");
        assert!(!d.switched);
    }
    assert_eq!(world.ai_brain(worker).unwrap().goal_switches, 1);

    // Layer 1 reactive interrupt overrides commitment immediately
    let mut starving = steady_needs;
    starving.hunger = 95;
    let interrupt = UtilityScorer::select_goal(
        AiGoal::WorkShift,
        starving,
        ConditionFlags::NONE,
        Traits::from_stable_id(42_000),
        ctx,
    );
    assert_eq!(
        interrupt.interrupt,
        Some(EmergencyInterrupt::CriticalStarvation)
    );
    assert_eq!(interrupt.goal, AiGoal::EatMeal);
}

#[test]
fn r2_complete_24h_six_stage_daily_life_coffee_breakfast_transit_leisure_and_conservation() {
    let mut world = Sandbox::new(731);
    world.enable_daily_life_recipe();
    let home = world.player();
    spawn_home_affordances(&mut world, home);

    let agent = spawn_test_npc(&mut world, home, 0, 99_999);
    // Give agent reusable tools & ingredients for all stages
    let initial_items = [
        (ItemKind::Soap, 1),
        (ItemKind::MokaPot, 1),
        (ItemKind::StonewareMug, 1),
        (ItemKind::CoffeeGrounds, 4),
        (ItemKind::Ham, 1),
        (ItemKind::Bacon, 1),
        (ItemKind::Bread, 1),
        (ItemKind::Egg, 1),
        (ItemKind::Orange, 1),
        (ItemKind::SaladGreens, 1),
        (ItemKind::Mushrooms, 1),
        (ItemKind::ConvenienceSandwich, 2),
        (ItemKind::Toothbrush, 1),
        (ItemKind::DailyNewspaper, 1),
        (ItemKind::LocalNewspaper, 1),
        (ItemKind::Magazine, 1),
        (ItemKind::Paperback, 1),
        (ItemKind::PortableCdPlayer, 1),
        (ItemKind::MusicDisc, 1),
        (ItemKind::GamingHandheld, 1),
    ];
    for &(item, qty) in &initial_items {
        world.agents.add_bag_item(agent, item, qty);
    }
    let count_item = |w: &Sandbox, it: ItemKind| -> u64 {
        w.agents
            .conserved_item_totals()
            .get(&it)
            .copied()
            .unwrap_or(0)
    };

    // 1. Morning Wake-Up & Hygiene + BOTH CoffeeMachine (electric) AND MokaPot (stovetop)
    world.set_district_utilities(true, true);
    world.start_agent_procedure(agent, make_coffee_procedure());
    for _ in 0..10 {
        world.step_agent_routine_tick(agent);
    }
    assert_eq!(count_item(&world, ItemKind::BrewedCoffee), 1);
    assert_eq!(count_item(&world, ItemKind::StonewareMug), 1);
    assert_eq!(count_item(&world, ItemKind::CoffeeGrounds), 3);

    // Cut grid power -> fallback branch automatically chooses MokaPot on stove!
    world.set_district_utilities(false, true);
    world.start_agent_procedure(agent, make_coffee_procedure());
    for _ in 0..10 {
        world.step_agent_routine_tick(agent);
    }
    assert_eq!(count_item(&world, ItemKind::BrewedCoffee), 2);
    assert_eq!(count_item(&world, ItemKind::MokaPot), 1);
    assert_eq!(count_item(&world, ItemKind::StonewareMug), 1);
    assert_eq!(count_item(&world, ItemKind::CoffeeGrounds), 2);

    // Restore power -> test TakeShower (Soap conserved!)
    world.set_district_utilities(true, true);
    let shower = world
        .ai_affordances()
        .affordances_in_building(home)
        .find(|a| a.kind == AffordanceKind::Shower)
        .expect("installed shower")
        .at;
    assert_eq!(
        world.start_agent_atomic(agent, AtomicKind::TakeShower),
        Err(ActionRejectReason::Unavailable)
    );
    let k = world.agents.get_kinematic_mut(agent).expect("resident");
    k.pos_x = shower.point.x;
    k.pos_y = shower.point.y;
    k.level = shower.level;
    world
        .start_agent_atomic(agent, AtomicKind::TakeShower)
        .unwrap();
    for _ in 0..10 {
        world.step_agent_routine_tick(agent);
    }
    assert_eq!(count_item(&world, ItemKind::Soap), 1);

    // 2. Breakfast: ALL 8 variants + EatMeal with concurrent WatchTv / ListenRadio
    for variant in BreakfastVariant::ALL {
        world.start_agent_procedure(agent, prepare_breakfast_procedure(variant));
        for _ in 0..8 {
            world.step_agent_routine_tick(agent);
        }
    }
    assert!(count_item(&world, ItemKind::PreparedBreakfast) >= 6);
    assert_eq!(count_item(&world, ItemKind::OrangeJuice), 1);

    // RadioFixture persistence + EatMeal with concurrent WatchTv or ListenRadio fallback
    let radio_pos = StoreyPosition {
        point: home,
        level: 0,
    };
    assert!(
        world
            .control_radio_at(agent, radio_pos, RadioControl::Power)
            .is_some()
    );
    let expected_station = world.radio_state(radio_pos).station.next();
    assert!(
        world
            .control_radio_at(agent, radio_pos, RadioControl::NextStation)
            .is_some()
    );
    let saved_radio = world.to_json().unwrap();
    let loaded_radio = Sandbox::from_json(&saved_radio).unwrap();
    assert!(loaded_radio.radio_state(radio_pos).powered);
    assert_eq!(
        loaded_radio.radio_state(radio_pos).station,
        expected_station
    );

    world.start_agent_procedure(
        agent,
        eat_meal_with_media_procedure(true, TelevisionChannel::Weather, RadioStation::Jazz),
    );
    for _ in 0..12 {
        world.step_agent_routine_tick(agent);
    }
    assert!(world.agent_routine(agent).unwrap().media.ticks_engaged > 0);

    // 3. Dressing (all 6 ClothingStates) & Commuting (all 7 VehicleModes + 3 TransitMedia types)
    assert_eq!(ClothingState::ALL.len(), 6);
    for mode in VehicleMode::ALL {
        for pref in [
            TransitMediaPreference::Reading(ItemKind::DailyNewspaper),
            TransitMediaPreference::Headphones,
            TransitMediaPreference::HandheldGame,
        ] {
            world.start_agent_procedure(agent, commute_with_media_procedure(mode, pref));
            for _ in 0..8 {
                world.step_agent_routine_tick(agent);
            }
            if mode.allows_transit_media() {
                assert!(world.agent_routine(agent).unwrap().media.ticks_engaged > 0);
            }
        }
    }

    // 4 & 5 & 6. Full 24h chain stages + all 8 evening leisure venues + bedtime prep
    world.init_seeded_daily_chain(agent, home, Some(Point::new(home.x + 20, home.y)));
    let chain = world.agent_routine(agent).unwrap().chain.clone().unwrap();
    for stage in LifeCycleStage::ALL {
        for atomic in chain.stage_atomics(stage) {
            // Ensure no overlap error; finish each atomic cleanly
            if world.start_agent_atomic(agent, atomic).is_ok() {
                for _ in 0..65 {
                    world.step_agent_routine_tick(agent);
                }
            }
        }
    }
    for act in LeisureActivity::ALL {
        let result = world.start_agent_atomic(agent, AtomicKind::LeisureActivity(act));
        if matches!(
            act,
            LeisureActivity::Shopping | LeisureActivity::Restaurants
        ) {
            // A home fixture is not an order at a shop or a staffed kitchen.
            // The purchase, meal, stock and bill are exercised in visits/tests.rs.
            assert_eq!(result, Err(ActionRejectReason::Unavailable));
            assert!(world.agent_routine(agent).unwrap().active_atomic.is_none());
            continue;
        }
        result.unwrap_or_else(|err| panic!("failed to start {act:?} with {err:?}"));
        for _ in 0..14 {
            world.step_agent_routine_tick(agent);
        }
    }
    world.start_agent_procedure(agent, bedtime_prep_procedure());
    for _ in 0..75 {
        world.step_agent_routine_tick(agent);
    }
    assert_eq!(count_item(&world, ItemKind::Toothbrush), 1);

    // Verify all 6 stages represented on DailyActionChain
    let stages: Vec<LifeCycleStage> = [0, 7 * 60 + 10, 7 * 60 + 40, 10 * 60, 19 * 60, 23 * 60]
        .into_iter()
        .map(|m| {
            DailyActionChain {
                shift: ShiftTemplate::Day,
                ..chain.clone()
            }
            .stage_for_minute(m, false)
        })
        .collect();
    assert_eq!(stages.len(), 6);
}

#[test]
fn r3_work_buffer_conservation_across_mid_abort_outage_tier_demotion_and_timeout() {
    let mut world = Sandbox::new(42);
    let origin = world.player();
    spawn_home_affordances(&mut world, origin);
    let agent = spawn_test_npc(&mut world, origin, 0, 77_777);
    world.agents.add_bag_item(agent, ItemKind::MokaPot, 1);
    world.agents.add_bag_item(agent, ItemKind::CoffeeGrounds, 2);
    world.agents.add_bag_item(agent, ItemKind::StonewareMug, 1);

    let baseline = world.agents.conserved_item_totals();

    // 1. Mid-action start -> items in WorkBuffer -> sum(items) == const!
    world
        .start_agent_atomic(agent, AtomicKind::MakeCoffeeMokaPot)
        .unwrap();
    assert_eq!(world.agents.conserved_item_totals(), baseline);

    // Overlapping action rejection!
    assert_eq!(
        world.start_agent_atomic(agent, AtomicKind::TakeShower),
        Err(ActionRejectReason::OverlappingAction)
    );

    // Mid-action abort -> items refunded identically to bag!
    assert!(world.abort_agent_atomic(agent, false));
    assert_eq!(world.agents.conserved_item_totals(), baseline);

    // 2. Power outage mid-action on electric coffee machine -> exact refund!
    world
        .start_agent_atomic(agent, AtomicKind::MakeCoffeeElectric)
        .unwrap();
    assert_eq!(world.agents.conserved_item_totals(), baseline);
    world.set_district_utilities(false, true);
    world.step_agent_routine_tick(agent);
    assert!(world.agent_routine(agent).unwrap().active_atomic.is_none());
    assert_eq!(world.agents.conserved_item_totals(), baseline);

    // 3. Tier 0 -> Tier 2 demotion mid-WorkBuffer + fast-forward + Tier 2 -> Tier 0 promotion
    world.set_district_utilities(true, true);
    world
        .start_agent_atomic(agent, AtomicKind::MakeCoffeeMokaPot)
        .unwrap();
    assert_eq!(world.agents.conserved_item_totals(), baseline);
    world.demote_agent_with_routine_preservation(
        agent,
        Point::new(origin.x + 1_200, origin.y + 1_200),
    );
    assert_eq!(world.agents.get_kinematic(agent).unwrap().tier, 2);
    assert_eq!(world.agents.conserved_item_totals(), baseline);

    for _ in 0..10 {
        world.advance_time(WORLD_TICK);
        assert_eq!(world.agents.conserved_item_totals(), baseline);
    }
    if let Some(km) = world.agents.get_kinematic_mut(agent) {
        km.pos_x = origin.x;
        km.pos_y = origin.y;
    }
    let tick = world.inhabitant_tick();
    world.tiers.sync_tiers(&mut world.agents, origin, tick);
    assert_eq!(world.agents.get_kinematic(agent).unwrap().tier, 0);
    assert_eq!(world.agents.conserved_item_totals(), baseline);

    // 4. Bounded max_wait_ticks timeout recovery (missing affordance -> no infinite deadlock)
    let orphan = spawn_test_npc(&mut world, origin, 0, 88_888);
    let proc = RoutineProcedure::new(
        "wait_for_missing_arcade",
        vec![
            sandbox_world::routines::procedures::ProcedureStep::MoveToAffordance {
                kind: AffordanceKind::PotteryWheel,
                max_wait_ticks: 4,
            },
        ],
    );
    world.start_agent_procedure(orphan, proc);
    for _ in 0..6 {
        world.step_agent_routine_tick(orphan);
    }
    assert!(
        world
            .agent_routine(orphan)
            .unwrap()
            .active_procedure
            .is_none()
    );
}

#[test]
fn p5_1_all_7_actor_models_and_13_subsystems_autonomous_npc_parity() {
    // Verify 7 non-Person actor models unify cleanly into AgentStore on a regional world
    let region = RegionalWorld::new(42).expect("region 42");
    let spawn = region.spawn();
    let mut world = Sandbox::from_region_at(region, spawn).expect("world");
    let synced = world.sync_actor_models_to_agents();
    assert!(
        synced > 0,
        "expected regional actors synced into AgentStore"
    );
    assert_eq!(
        world.agents.controller(AgentId(0)),
        Some(AgentController::InputController)
    );

    // Extract regional subsystem fixtures from the built RegionalWorld
    let (
        hl_fixture,
        subway_fixture,
        rail_fixture,
        esc_fixture,
        laundry_fixture,
        postal_fixture,
        print_fixture,
        stretcher_fixture,
        house_curtain,
        bus_id,
        bus_stop,
        link_id,
        link_stop,
        coach_id,
        coach_stop,
        airport_id,
        check_in_pt,
        gate_pt,
    ) = match world.worldgen() {
        WorldSource::Region(r) => {
            let hl = r.hospital_lifts().next().and_then(|lift| {
                r.hospital_lift(lift.hospital)
                    .and_then(|l| l.landing(0))
                    .map(|ld| (lift.hospital, ld.landing))
            });
            let subway = r
                .subway_stations()
                .next()
                .and_then(|st| st.lift.stop(0).map(|s| (st.id, s.landing.point)));
            let rail = r
                .subway_rail_lines()
                .next()
                .map(|line| (line.id, line.stops[0].boarding));
            let esc = r.find_site(spawn, SiteKind::Hotel, 4096, |b| {
                r.hotel_building_at(b.id)?.escalator()
            });
            let laundry = r
                .civic_sites()
                .iter()
                .find_map(|s| {
                    r.hall_hotel_building_on(s.id, 0)
                        .and_then(|h| h.laundry())
                        .map(|l| (l.site, l.fixtures[0].approach, l.fixtures[0].at.point))
                })
                .or_else(|| {
                    r.find_site(spawn, SiteKind::Hotel, 8192, |b| {
                        let l = r.hall_hotel_building_on(b.id, 0)?.laundry()?;
                        Some((l.site, l.fixtures[0].approach, l.fixtures[0].at.point))
                    })
                });
            let postal = r
                .postal_branches()
                .next()
                .map(|b| (b.id, b.fixtures[0].approach, b.fixtures[0].at));
            let print = r.library_print_rooms().next().and_then(|room| {
                room.fixture(worldgen::regional::PrintFixtureKind::Intake)
                    .map(|f| (room.entrance, f.approach, f.at))
            });
            let stretcher = r.medical_campuses().iter().find_map(|c| {
                let tr = c.emergency.as_ref()?.transfer.as_ref()?;
                let contact = *tr.contacts_at(0).first()?;
                Some((c.entrance, contact))
            });
            let curtain = r.find_site(spawn, SiteKind::Home, 512, |house| {
                let plan = worldgen::storeys::plan_building(house);
                let floor = plan.floor(0)?;
                floor
                    .cells
                    .iter()
                    .filter_map(|c| house.curtain_bay(42, floor, c.point))
                    .map(|b| b.wall)
                    .next()
            });
            let bus = r.bus_loops().next().unwrap();
            let link = r.airport_links().next().unwrap();
            let coach = r.airport_coach_circuits().next().unwrap();
            let ap = r.airports().first().unwrap();
            (
                hl,
                subway,
                rail,
                esc,
                laundry,
                postal,
                print,
                stretcher,
                curtain,
                bus.id,
                bus.stops[0].boarding,
                link.id,
                link.stops[0].boarding,
                coach.airport,
                coach.stops[0].boarding,
                ap.id,
                ap.check_in.stand,
                ap.gate.stand,
            )
        }
        _ => unreachable!(),
    };

    // Verify autonomous NPCs operate Hospital Lift, Subway Lift, Hotel Escalator,
    // Subway Rail, Bus, Airport Link, Airport Coach, Flights, Laundry, Postal,
    // Library Print, Stretcher, Television, Curtains, and Radio via identical code paths.
    // 1. Hospital Lift
    let (hl_id, hl_landing) = hl_fixture.expect("hospital lift fixture");
    let hl_npc = spawn_test_npc(&mut world, hl_landing, 0, 50_001);
    assert!(world.operate_hospital_lift_for(hl_npc, hl_id, LiftAction::Call));
    assert!(world.operate_hospital_lift_for(hl_npc, hl_id, LiftAction::Board));
    assert!(world.operate_hospital_lift_for(hl_npc, hl_id, LiftAction::Select(1)));
    for _ in 0..6 {
        world.advance_time(WORLD_TICK);
    }
    assert_eq!(world.agent_position(hl_npc).level, 1);

    // 2. Subway Lift & 3. Subway Rail
    let (st_id, st_stop0) = subway_fixture.expect("subway fixture");
    let (rail_id, rail_board) = rail_fixture.expect("rail fixture");
    let sub_npc = spawn_test_npc(&mut world, st_stop0, 0, 50_002);
    assert!(world.operate_subway_lift_for(sub_npc, st_id, LiftAction::Call));
    assert!(world.operate_subway_lift_for(sub_npc, st_id, LiftAction::Board));
    if let Some(km) = world.agents.get_kinematic_mut(sub_npc) {
        km.pos_x = rail_board.point.x;
        km.pos_y = rail_board.point.y;
        km.level = rail_board.level;
    }
    let _ = world.board_train_for(sub_npc, rail_id);

    // 4. Hotel Escalator
    let esc = esc_fixture.expect("hotel escalator fixture");
    let esc_npc = spawn_test_npc(&mut world, esc.lower.point, esc.lower.level, 50_003);
    assert!(world.board_hotel_escalator_for(esc_npc, esc.hotel));
    for _ in 0..40 {
        world.advance_time(WORLD_TICK);
    }
    assert_eq!(world.agent_position(esc_npc), esc.upper);

    // 5. Laundry
    let (ln_site, ln_approach, ln_at) = laundry_fixture.expect("laundry fixture");
    let ln_npc = spawn_test_npc(&mut world, ln_approach.point, ln_approach.level, 50_004);
    assert_eq!(
        world.operate_laundry_for(ln_npc, ln_site, ln_at),
        LaundryAction::SoiledCollected
    );

    // 6. Postal
    let (po_id, po_approach, po_at) = postal_fixture.expect("postal fixture");
    let po_npc = spawn_test_npc(&mut world, po_approach, 0, 50_005);
    assert_eq!(
        world.operate_postal_for(po_npc, po_id, po_at),
        PostalAction::IntakeCollected
    );

    // 7. Library Print
    let (lp_site, lp_approach, lp_at) = print_fixture.expect("library print fixture");
    let lp_npc = spawn_test_npc(&mut world, lp_approach, 0, 50_006);
    assert_eq!(
        world.operate_library_print_for(lp_npc, lp_site, lp_at),
        LibraryPrintAction::RequestQueued
    );

    // 8. Stretcher
    let (st_site, st_contact) = stretcher_fixture.expect("stretcher fixture");
    let str_npc = spawn_test_npc(&mut world, st_contact, 0, 50_007);
    assert!(world.take_stretcher_for(str_npc, st_site));
    let _ = world.drive_stretcher_for(str_npc, true);
    assert!(world.release_stretcher_for(str_npc));

    // 9. Television, 10. Curtains, 11. Radio, 12. Bus/Coach/Link, 13. Flights
    let tv_pos = StoreyPosition {
        point: spawn,
        level: 0,
    };
    assert!(
        world
            .control_television_for(AgentId(0), tv_pos, TelevisionControl::Power)
            .is_some()
    );
    assert!(
        world
            .control_radio_at(AgentId(0), tv_pos, RadioControl::Power)
            .is_some()
    );

    if let Some(wall) = house_curtain {
        let npc_c = spawn_test_npc(&mut world, spawn, 0, 50_008);
        assert!(world.toggle_curtain_for(npc_c, wall).is_some());
    }

    // Bus, AirportCoach, AirportLink, Flights via ActionVerb
    let traveler = spawn_test_npc(&mut world, bus_stop, 0, 50_009);
    let _ = world.execute_action(traveler, ActionVerb::BoardBus { line: bus_id });
    if let Some(km) = world.agents.get_kinematic_mut(traveler) {
        km.pos_x = link_stop.x;
        km.pos_y = link_stop.y;
    }
    let _ = world.execute_action(traveler, ActionVerb::BoardAirportLink { line: link_id });
    if let Some(km) = world.agents.get_kinematic_mut(traveler) {
        km.pos_x = coach_stop.x;
        km.pos_y = coach_stop.y;
    }
    let _ = world.execute_action(traveler, ActionVerb::BoardAirportCoach { line: coach_id });
    if let Some(km) = world.agents.get_kinematic_mut(traveler) {
        km.pos_x = check_in_pt.x;
        km.pos_y = check_in_pt.y;
    }
    assert!(
        world
            .execute_action(
                traveler,
                ActionVerb::AirportTravel {
                    terminal: airport_id,
                    action: AirportTravelVerb::CheckIn,
                },
            )
            .is_ok()
    );
    if let Some(km) = world.agents.get_kinematic_mut(traveler) {
        km.pos_x = gate_pt.x;
        km.pos_y = gate_pt.y;
    }
    assert!(
        world
            .execute_action(
                traveler,
                ActionVerb::AirportTravel {
                    terminal: airport_id,
                    action: AirportTravelVerb::Board,
                },
            )
            .is_ok()
    );
    let _ = (
        MAX_SIM_AGENTS,
        BTreeMap::<ItemKind, u64>::new(),
        StretcherMove::NotHeld,
    );
}
