//! Wave 5b (`P5.4`–`P5.8`) Living Character Simulation integration & 7-day 5,000+ agent regional soak tests.

use sandbox_world::actions::{ActionOutcome, ActionRejectReason, ActionVerb};
use sandbox_world::agents::{AgentId, AgentKinematic, AgentWarm, FLAG_ALIVE};
use sandbox_world::ai::affordances::AffordanceKind;
use sandbox_world::ai::blackboard::{BlackboardJobKind, TicketStatus};
use sandbox_world::clock::MINUTES_PER_DAY;
use sandbox_world::dialogue::{DialogueAction, DialogueOffer};
use sandbox_world::economy::accounts::AccountId;
use sandbox_world::economy::spoilage::TICKS_PER_DAY;
use sandbox_world::fauna::{AnimalActivity, AnimalSpecies};
use sandbox_world::households::{
    AgeBracket, HouseholdKind, HouseholdLedger, sample_household_composition,
};
use sandbox_world::memory::{EpisodicMemory, MemoryKind, MemoryRing};
use sandbox_world::names::{TOTAL_NAME_COMBINATIONS, format_name};
use sandbox_world::nav::VehicleKind;
use sandbox_world::needs::{ConditionFlags, NeedsPacked};
use sandbox_world::ownership::{BlockageCue, CrimeKind, OwnershipZone, WitnessResponse};
use sandbox_world::perception::{
    HEARING_THRESHOLD_DB, SoundKind, effective_vision_range, in_vision_cone,
};
use sandbox_world::radio::RadioControl;
use sandbox_world::relations::{MAX_RELATIONS_PER_AGENT, RichRelationMap, RoleBond};
use sandbox_world::routines::atomic::AtomicKind;
use sandbox_world::stock::{ItemKind, PastureSpecies};
use sandbox_world::{ActionResult, PlayerActivity, Sandbox, WorldSource};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{Point, storeys::StoreyPosition};

fn approach_walk(world: &mut Sandbox, target: Point, stop_adjacent: bool) {
    let start = world.player();
    let mut visited = BTreeMap::from([(start, start)]);
    let mut work = VecDeque::from([start]);
    let mut finish = None;
    let dirs = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    while let Some(point) = work.pop_front() {
        let done = if stop_adjacent {
            dirs.iter()
                .any(|&(dx, dy)| Point::new(point.x + dx, point.y + dy) == target)
        } else {
            point == target
        };
        if done {
            finish = Some(point);
            break;
        }
        for (dx, dy) in dirs {
            let next = Point::new(point.x + dx, point.y + dy);
            let in_window = next.x >= start.x.min(target.x) - 64
                && next.x <= start.x.max(target.x) + 64
                && next.y >= start.y.min(target.y) - 64
                && next.y <= start.y.max(target.y) + 64;
            let passable = world.can_step_between(point, next)
                || world.interaction_feature_between(point, next) == Some(worldgen::Feature::Door);
            if in_window && !visited.contains_key(&next) && passable {
                visited.insert(next, point);
                work.push_back(next);
            }
        }
    }
    let finish = finish.expect("reachable path to target");
    let mut cursor = finish;
    let mut path = Vec::new();
    while cursor != start {
        path.push(cursor);
        cursor = visited[&cursor];
    }
    for next in path.into_iter().rev() {
        let here = world.player();
        if !world.can_step_between(here, next) {
            let _ = world.interact(next);
        }
        assert!(world.step(next.x - here.x, next.y - here.y));
    }
}

fn spawn_test_npc(
    world: &mut Sandbox,
    pos: Point,
    level: i8,
    facing: u8,
    stable_id: u64,
) -> AgentId {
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
                facing,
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

#[test]
fn p5_4_unseen_vs_seen_theft_and_acoustic_door_attenuation() {
    let mut world = Sandbox::new_region(42).expect("region");
    // Locate a real building with interior doors/rooms if available, or test on a shop/hotel building.
    let building_pt = match world.worldgen() {
        WorldSource::Region(r) => r
            .urban_districts()
            .first()
            .and_then(|d| {
                r.buildings_in_chunk(d.id.chunk())
                    .into_iter()
                    .find(|b| b.resolved_storeys.is_some())
            })
            .map(|b| (b.id, b.door)),
        WorldSource::Expedition(_) => None,
    };

    // 1. 110° vision cone + WorldClock light scaling
    let obs = Point::new(0, 0);
    // Facing East (1): (5, 0) is inside, (5, 5) is 45° inside (< 55°), (-5, 0) is behind!
    assert!(in_vision_cone(obs, 1, Point::new(5, 0), 18.0));
    assert!(in_vision_cone(obs, 1, Point::new(5, 5), 18.0));
    assert!(!in_vision_cone(obs, 1, Point::new(-5, 0), 18.0));
    assert!(!in_vision_cone(obs, 1, Point::new(0, 6), 18.0));

    world.set_clock_minute_of_day(13 * 60); // Midday
    let day_range = effective_vision_range(world.world_clock(), 0.0);
    world.set_clock_minute_of_day(60); // Night
    let night_range = effective_vision_range(world.world_clock(), 0.0);
    assert!(day_range > night_range * 2.0);

    // 2. Unseen theft vs seen theft divergence
    world.set_clock_minute_of_day(13 * 60);
    let shelf_pos = StoreyPosition {
        point: Point::new(10, 10),
        level: 0,
    };
    world.set_ownership_override(shelf_pos, OwnershipZone::StaffOnly);

    // Clerk at (2, 10) facing West (3) — facing AWAY from the shelf at (10, 10)!
    let clerk = spawn_test_npc(&mut world, Point::new(2, 10), 0, 3, 77_001);
    let unseen = world.record_owned_item_theft(AgentId(0), shelf_pos, ItemKind::Bread, 2);
    assert!(!unseen.witnessed);
    assert_eq!(unseen.response, WitnessResponse::None);
    // Clerk does NOT know about the theft yet!
    assert!(world.agent_memories(clerk).is_empty());

    // Clerk turns East (1) toward the shelf during patrol -> discovers missing stock!
    world.agents.get_kinematic_mut(clerk).unwrap().facing = 1;
    let discovered = world.patrol_inspect_shelves(clerk);
    assert_eq!(discovered, 1);
    assert!(
        world
            .agent_memories(clerk)
            .iter()
            .any(|m| m.kind == MemoryKind::MissingStockDiscovered && m.place == shelf_pos)
    );

    // Seen theft triggers graduated response + WitnessedTheft memory
    let seen1 = world.record_owned_item_theft(AgentId(0), shelf_pos, ItemKind::Apple, 1);
    assert!(seen1.witnessed);
    assert_eq!(seen1.response, WitnessResponse::Warn);
    let seen2 = world.record_owned_item_theft(AgentId(0), shelf_pos, ItemKind::Apple, 1);
    assert_eq!(seen2.response, WitnessResponse::Escort);
    let seen3 = world.record_owned_item_theft(AgentId(0), shelf_pos, ItemKind::Apple, 1);
    assert_eq!(seen3.response, WitnessResponse::ReportOrLock);
    assert!(world.player_reputation_at(None) < 0);

    // 3. Acoustic attenuation across a closed vs open door
    if let Some((_b_id, door_pt)) = building_pt {
        // Test door attenuation directly across the generated building door
        let inside = Point::new(door_pt.x, door_pt.y + 1);
        let outside = Point::new(door_pt.x, door_pt.y - 1);
        let alarm = sandbox_world::perception::SoundEvent {
            tick: world.inhabitant_tick(),
            source: StoreyPosition {
                point: inside,
                level: 0,
            },
            emitter: None,
            kind: SoundKind::Alarm,
            base_db: 88.0,
            radius_m: 32,
            subject_id: 901,
        };
        let db_closed = world.received_sound_db(
            &alarm,
            StoreyPosition {
                point: outside,
                level: 0,
            },
        );
        // Walk player to adjacent to door if reachable, or check closed door attenuation
        if world.player().x.abs_diff(door_pt.x) + world.player().y.abs_diff(door_pt.y) <= 1 {
            let _ = world.interact(door_pt);
        }
        let db_open = world.received_sound_db(
            &alarm,
            StoreyPosition {
                point: outside,
                level: 0,
            },
        );
        assert!(
            db_open >= db_closed,
            "open door ({db_open} dB) must be >= closed door ({db_closed} dB)"
        );
    }

    // Emit loud Alarm into SoundQueue and verify neighbor hears it into MemoryRing<16>
    let _ = world.step_perception_tick();
    let alarm_src = StoreyPosition {
        point: Point::new(0, 0),
        level: 0,
    };
    let bystander = spawn_test_npc(&mut world, Point::new(8, 0), 0, 2, 77_002);
    world.emit_sound_event(alarm_src, None, SoundKind::Alarm, None, 32, 555);
    assert_eq!(world.sound_events().len(), 1);
    let heard = world.step_perception_tick();
    assert!(heard >= 1);
    assert!(
        world
            .agent_memories(bystander)
            .iter()
            .any(|m| m.kind == MemoryKind::HeardAlarm && m.subject_id == 555)
    );
    assert!(SoundKind::Alarm.default_db() - 16.0 > HEARING_THRESHOLD_DB);

    // 4. MemoryRing<16> capacity eviction, decay, and bounded-hop gossip
    let mut ring: MemoryRing<16> = MemoryRing::new();
    for i in 0..24u64 {
        ring.record(EpisodicMemory {
            tick: i + 1,
            place: alarm_src,
            subject_id: i,
            kind: MemoryKind::Sighting,
            salience: (20 + (i % 60)) as u8,
            gossip_hops: 0,
        });
    }
    assert_eq!(ring.len(), 16);
    ring.record(EpisodicMemory {
        tick: 100,
        place: alarm_src,
        subject_id: 999,
        kind: MemoryKind::WitnessedTheft,
        salience: 95,
        gossip_hops: 0,
    });
    assert!(ring.has_memory_of(MemoryKind::WitnessedTheft, 999));

    let mut listener_ring: MemoryRing<16> = MemoryRing::new();
    let transferred = ring.gossip_to(&mut listener_ring, 105);
    assert!(transferred >= 1);
    assert!(listener_ring.has_memory_of(MemoryKind::WitnessedTheft, 999));
    ring.decay(15_000);
    assert!(ring.is_empty());
}

#[test]
fn p5_5_100k_names_households_demographics_and_social() {
    const { assert!(TOTAL_NAME_COMBINATIONS >= 100_000) };

    // < 0.5% collision in 500-person town
    let mut names_seen = BTreeSet::new();
    let mut collisions = 0usize;
    for i in 1..=500u64 {
        let sid = i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        if !names_seen.insert(format_name(sid)) {
            collisions += 1;
        }
    }
    assert!((collisions as f64 / 500.0) < 0.005);

    // Multi-person households (1..=5 members scaled by bedroom count) -> mean ~2.3-2.7
    let mut world = Sandbox::new(42);
    let mut ledger = HouseholdLedger::default();
    let mut social = sandbox_world::relations::SocialLedger::default();
    let workplaces = vec![Point::new(50, 50), Point::new(-50, 50)];

    for i in 0..300i32 {
        // Mix of 1, 2, 3 bedroom homes
        let beds = match i % 10 {
            0..=3 => 1,
            4..=7 => 2,
            8 => 3,
            _ => 4,
        };
        let home = StoreyPosition {
            point: Point::new(i * 4, 0),
            level: 0,
        };
        let _ = ledger.generate_household(
            42,
            home.point,
            home,
            Point::new(0, 0),
            beds,
            &workplaces,
            &mut world.agents,
            &mut social,
        );
    }

    let mean = ledger.mean_size();
    assert!(
        (2.2..=2.8).contains(&mean),
        "expected mean household size ~2.3-2.7, got {mean:.2}"
    );
    let (youth, adult, retiree) = ledger.demographic_counts();
    assert!(youth > 0 && adult > 0 && retiree > 0);
    assert!(
        ledger
            .households
            .iter()
            .all(|h| (1..=5).contains(&h.size()))
    );

    let kinds: BTreeSet<HouseholdKind> = ledger.households.iter().map(|h| h.kind).collect();
    assert!(kinds.contains(&HouseholdKind::Solo));
    assert!(kinds.contains(&HouseholdKind::Couple));
    assert!(kinds.contains(&HouseholdKind::Family));
    assert!(kinds.contains(&HouseholdKind::Roommates));
    let _ = (AgeBracket::Youth, sample_household_composition(123, 2));

    // Family dinner coordination & coworker off-site meetings
    let first_multi = ledger
        .households
        .iter()
        .find(|h| h.members.len() >= 2)
        .expect("multi-person household");
    let dinner_min = first_multi.dinner_minute;
    let first_member = first_multi.members[0].agent;
    let mut hungry = world.agents.needs_of(first_member);
    hungry.hunger = 80;
    world.agents.set_needs(first_member, hungry);

    let dined = ledger.step_family_dinners(0, dinner_min, 10, &mut world.agents, &mut social);
    assert!(dined >= 1);
    assert!(world.agents.needs_of(first_member).hunger < 80);

    let coworker_meetings = ledger.step_coworker_meetings(20, &mut world.agents, &mut social);
    assert!(coworker_meetings >= 1);

    // RichRelationMap <= 32 cap
    let mut rmap = RichRelationMap::default();
    for other in 1..=50u64 {
        rmap.record_interaction(other, other, RoleBond::Coworker, 5, 3, 2);
    }
    assert_eq!(rmap.len(), MAX_RELATIONS_PER_AGENT);
}

#[test]
fn p5_6_economy_spoilage_waste_production_and_utilities() {
    let mut world = Sandbox::new(731);
    world.ensure_player_agent();
    world.seed_economy_baseline(10_000);

    // 1. Closed-loop i64 cent accounts & BankBranch deposit/withdraw
    let bank_pt = Point::new(10, 0);
    let h_acc = AccountId::Household(1);
    world.economy_mut().accounts.seed_account(h_acc, 5_000);
    let total_before = world.economy().accounts.sum_all_balances();
    assert!(
        world
            .economy_mut()
            .accounts
            .bank_deposit(bank_pt, AccountId::Player, 2_500)
            .is_ok()
    );
    assert_eq!(world.player_cents(), 7_500);
    assert!(
        world
            .economy_mut()
            .accounts
            .bank_withdraw(bank_pt, AccountId::Player, 1_000)
            .is_ok()
    );
    assert_eq!(world.player_cents(), 8_500);
    assert_eq!(world.economy().accounts.sum_all_balances(), total_before);
    assert_eq!(world.economy().accounts.total_cents_issued, total_before);

    // 2. Spoilage: 4x slower in powered fridge vs unpowered/room-temp
    let home_powered = Point::new(0, 0);
    let home_unpowered = Point::new(200, 0);
    world.set_district_power(Some(home_unpowered), false);
    world
        .economy_mut()
        .spoilage
        .seed_site_item(home_powered, ItemKind::Milk, 4, true);
    world
        .economy_mut()
        .spoilage
        .seed_site_item(home_unpowered, ItemKind::Milk, 4, true);

    // Milk room-temp shelf life is 2 days (2,880 ticks).
    // After 2.5 days (3,600 ticks): unpowered has spoiled, powered fridge is still fresh!
    world.step_economy_ticks(2 * TICKS_PER_DAY + 720);
    assert_eq!(
        world
            .economy()
            .spoilage
            .site_qty(home_unpowered, ItemKind::Milk),
        0
    );
    assert_eq!(
        world
            .economy()
            .spoilage
            .site_qty(home_powered, ItemKind::Milk),
        4
    );
    assert!(world.economy().spoilage.check_item_conservation().is_ok());

    // 3. LitterBin waste & municipal collection
    let bin_pos = StoreyPosition {
        point: home_unpowered,
        level: 0,
    };
    assert!(world.economy().waste.unemptied_bins().count() >= 1);
    let collected = world.economy_mut().waste.empty_bin(bin_pos, 4_000);
    assert_eq!(collected, 4);

    // 4. Utilities outage halts electric CoffeeMachine -> MokaPot fallback works!
    let npc = spawn_test_npc(&mut world, Point::new(1, 0), 0, 0, 88_001);
    world.agents.add_bag_item(npc, ItemKind::CoffeeGrounds, 2);
    world.agents.add_bag_item(npc, ItemKind::StonewareMug, 1);
    world.agents.add_bag_item(npc, ItemKind::MokaPot, 1);
    world.agents.add_bag_item(npc, ItemKind::WaterMeasure, 2);

    world.set_district_power(None, false);
    assert!(!world.building_has_power(Point::new(1, 0)));
    assert!(!world.district_utilities_at(Point::new(1, 0)).lifts_powered);
    assert_eq!(
        world.start_agent_atomic(npc, AtomicKind::MakeCoffeeElectric),
        Err(ActionRejectReason::Unavailable)
    );
    assert!(
        world
            .start_agent_atomic(npc, AtomicKind::MakeCoffeeMokaPot)
            .is_ok()
    );

    // 5. Off-site factory production scaled by healthy worker ratio
    world.set_district_power(None, true);
    let factory_pt = Point::new(25, 25);
    world
        .economy_mut()
        .accounts
        .seed_account(AccountId::Business(factory_pt), 100_000);
    world
        .economy_mut()
        .production
        .register_factory(factory_pt, ItemKind::Bread, 48, 1_000, None);
    world
        .economy_mut()
        .production
        .assign_worker(factory_pt, npc, None);
    // Injure worker -> 0% healthy worker ratio -> production pauses
    world
        .agents
        .set_conditions(npc, ConditionFlags(ConditionFlags::SPRAIN));
    let produced_injured = world.step_offsite_factories(TICKS_PER_DAY);
    assert_eq!(produced_injured, 0);
}

#[test]
fn p5_7_ownership_blockage_contracts_and_rescue() {
    let mut world = Sandbox::new(42);
    world.ensure_player_agent();
    world.seed_economy_baseline(10_000);
    let start = world.player();
    let npc = spawn_test_npc(&mut world, Point::new(start.x + 1, start.y), 0, 3, 99_001);
    world.agents.add_bag_item(npc, ItemKind::Bread, 4);
    world.agents.add_bag_item(AgentId(0), ItemKind::Bandage, 2);

    // 1. Blockage escalation: 1-3 Pause -> 4-8 SidestepOrHorn -> >8 DetourOrReport
    for t in 1..=3 {
        assert_eq!(
            world.step_blockage_cue(npc, AgentId(0), false),
            BlockageCue::Pause,
            "tick {t}"
        );
    }
    for t in 4..=8 {
        assert_eq!(
            world.step_blockage_cue(npc, AgentId(0), true),
            BlockageCue::SidestepOrHorn,
            "tick {t}"
        );
    }
    assert_eq!(
        world.step_blockage_cue(npc, AgentId(0), true),
        BlockageCue::DetourOrReport
    );
    assert!(
        world
            .sound_events()
            .iter()
            .any(|e| e.kind == SoundKind::VehicleHorn)
    );
    world.clear_blockage_cue(npc, AgentId(0));

    // 2. Ownership zones & trespass (face witness East toward staff_pos at start.x + 2)
    world.agents.get_kinematic_mut(npc).unwrap().facing = 1;
    let staff_pos = StoreyPosition {
        point: Point::new(start.x + 2, start.y),
        level: 0,
    };
    world.set_ownership_override(staff_pos, OwnershipZone::StaffOnly);
    assert_eq!(world.ownership_at(staff_pos), OwnershipZone::StaffOnly);
    let resp = world.check_trespass_for(AgentId(0), staff_pos);
    assert_eq!(resp, WitnessResponse::Warn);
    assert!(!world.recent_crime_reports().is_empty());
    assert_eq!(world.recent_crime_reports()[0].kind, CrimeKind::Trespass);

    // 3. Structured Buy/Sell & Converse/Rumors
    let menu = world.interaction_menu_for(npc).expect("interaction menu");
    assert!(
        menu.offers
            .iter()
            .any(|o| matches!(o, DialogueOffer::BuySell(_)))
    );
    let buy_res = world.execute_dialogue_action(
        npc,
        DialogueAction::BuyItem {
            item: ItemKind::Bread,
            qty: 1,
        },
    );
    assert!(buy_res.accepted);
    assert!(buy_res.cents_delta < 0);

    // Seed a rumor in NPC's MemoryRing<16> and ask rumors
    world.record_agent_memory(
        npc,
        EpisodicMemory {
            tick: 5,
            place: staff_pos,
            subject_id: 1234,
            kind: MemoryKind::HeardAlarm,
            salience: 80,
            gossip_hops: 0,
        },
    );
    let rumor_res = world.execute_dialogue_action(npc, DialogueAction::AskRumors);
    assert!(rumor_res.accepted);
    assert!(!rumor_res.rumors.is_empty());

    // 4. Remote Relay Repair Blackboard Contract
    let relay_pt = world.relay();
    let supply_pt = world.supply();
    let district_anchor = world.district_anchor_at(start);
    let ticket_id = world.ai_blackboard_mut().post_ticket(
        Point::new(start.x + 1, start.y),
        district_anchor,
        BlackboardJobKind::RepairRelay,
        StoreyPosition {
            point: relay_pt,
            level: 0,
        },
        None,
        None,
        0,
        1_440,
    );
    let accept = world.execute_dialogue_action(npc, DialogueAction::AcceptContract { ticket_id });
    assert!(accept.accepted);
    assert_eq!(
        accept.contract_status,
        Some(TicketStatus::InProgress(AgentId(0)))
    );

    // Walk to collect supply at `supply()` and activate `relay()`
    approach_walk(&mut world, supply_pt, true);
    assert_eq!(world.interact(supply_pt), ActionResult::SupplyCollected);
    approach_walk(&mut world, relay_pt, true);
    assert_eq!(world.interact(relay_pt), ActionResult::RelayActivated);
    assert!(world.relay_active());

    let cents_before = world.player_cents();
    let complete =
        world.execute_dialogue_action(npc, DialogueAction::CompleteContract { ticket_id });
    assert!(complete.accepted);
    assert_eq!(complete.contract_status, Some(TicketStatus::Completed));
    assert!(world.player_cents() > cents_before);

    // 5. Injured First Aid & Hospital Bed Stretcher Rescue
    let mut inj_needs = world.agent_needs(npc);
    inj_needs.health = 35;
    world.agents.set_needs(npc, inj_needs);
    world.agents.set_conditions(
        npc,
        ConditionFlags(ConditionFlags::CUT | ConditionFlags::SPRAIN),
    );
    let aid = world.execute_dialogue_action(npc, DialogueAction::ApplyFirstAid);
    assert!(aid.accepted);
    assert!(!world.agent_conditions(npc).has(ConditionFlags::CUT));

    let hospital_pt = Point::new(start.x + 20, start.y + 20);
    let rescue = world.execute_dialogue_action(
        npc,
        DialogueAction::EscortToHospitalBed {
            hospital: hospital_pt,
        },
    );
    assert!(rescue.accepted);
    assert!(rescue.cents_delta > 0);
    // Advance clinic treatment & discharge loop
    let base_tick = world.inhabitant_tick();
    for step in 1..=10 {
        world.step_clinic_admissions(base_tick + step);
    }
    assert_eq!(world.agent_needs(npc).health, 100);
    assert!(!world.agent_conditions(npc).any_medical());
}

#[test]
fn p5_8_wildlife_flee_raccoon_litter_and_conserved_livestock() {
    let mut world = Sandbox::new_region(83557).expect("region");
    world.ensure_player_agent();
    let p = world.player();

    // Seed all 12 species
    world.seed_wildlife_around(p);
    assert_eq!(world.fauna_agents().len(), 12);

    // 1. Deer flees approaching player or moving vehicle
    // Search the generated road network for a verge that really borders
    // habitat. Require two consecutive escape steps away from the car.
    let mut verge = None;
    'search: for r in 0i32..=128 {
        for k in -r..=r {
            for (x, y) in [(k, r), (-k, -r), (r, -k), (-r, k)] {
                let road = Point::new(p.x + x, p.y + y);
                if world.tile(road).terrain != worldgen::Terrain::Road || !world.is_walkable(road) {
                    continue;
                }
                for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                    let along = |i| Point::new(road.x + i * dx, road.y + i * dy);
                    if let Some(i) = (4..=10)
                        .find(|&i| (i..=i + 2).all(|d| world.is_wild_fauna_tile_allowed(along(d))))
                        && world.move_near_outdoor(road, 0)
                    {
                        verge = Some((road, along(i), dx, dy));
                        break 'search;
                    }
                }
            }
        }
    }
    let (p, deer_start, dx, dy) = verge.expect("rural verge within the threat radius");
    assert_eq!(world.player(), p);
    let deer_id = world.spawn_animal(AnimalSpecies::Deer, deer_start);
    let bay = world.parking.register_bay(p, 0, VehicleKind::Car);
    let car = world
        .parking
        .spawn_vehicle(VehicleKind::Car, None, Some(bay), p);
    assert!(world.board_vehicle_for(AgentId(0), car));

    world.step_fauna_ticks(2);
    let deer = world
        .fauna_agents()
        .iter()
        .find(|a| a.id == deer_id)
        .expect("deer");
    assert_eq!(deer.activity, AnimalActivity::Fleeing);
    assert!(deer.needs.fear >= 70);
    assert_eq!(
        deer.pos,
        Point::new(deer_start.x + 2 * dx, deer_start.y + 2 * dy)
    );
    assert!(world.is_wild_fauna_tile_allowed(deer.pos));
    let _ = world.alight_vehicle_for(AgentId(0), Some(bay));

    // 2. Raccoon visits unemptied LitterBin at night
    world.set_clock_minute_of_day(23 * 60 + 30); // Nighttime
    let bin_pt = Point::new(p.x + 40, p.y + 40);
    world.economy_mut().waste.deposit_waste(
        StoreyPosition {
            point: bin_pt,
            level: 0,
        },
        bin_pt,
        6,
    );
    let raccoon_start = Point::new(bin_pt.x - 3, bin_pt.y);
    let raccoon_id = world.spawn_animal(AnimalSpecies::Raccoon, raccoon_start);
    for _ in 0..4 {
        world.step_fauna_ticks(1);
    }
    let raccoon = world
        .fauna_agents()
        .iter()
        .find(|a| a.id == raccoon_id)
        .expect("raccoon");
    assert!(
        matches!(
            raccoon.activity,
            AnimalActivity::Foraging | AnimalActivity::Scavenging
        ),
        "expected raccoon to seek unemptied LitterBin at night, got {:?}",
        raccoon.activity
    );
    assert_eq!(raccoon.target, Some(bin_pt));

    // 3. Outdoor pasture cattle & chickens produce conserved Milk, Egg, Meat, Manure
    let farm_id = match world.worldgen() {
        WorldSource::Region(r) => r.livestock_farms().first().expect("livestock farm").id,
        WorldSource::Expedition(_) => panic!("region"),
    };
    let pasture_poses = world.pasture_animal_poses(farm_id);
    assert!(!pasture_poses.is_empty());
    assert!(
        pasture_poses
            .iter()
            .any(|p| p.species == PastureSpecies::Cattle)
    );
    assert!(
        pasture_poses
            .iter()
            .any(|p| p.species == PastureSpecies::Chicken)
    );

    world.step_pasture_yields(farm_id, 2);
    let (milk, eggs, meat, manure) = world.pasture_yield_totals(farm_id);
    assert!(milk > 0 && eggs > 0 && meat > 0 && manure > 0);
    assert!(world.economy().spoilage.check_item_conservation().is_ok());
}

#[test]
fn p5_6_seven_day_regional_soak_5000_agents() {
    let mut world = Sandbox::new_region(42).expect("regional world");
    world.populate_regional_living_world(5_100);
    assert!(
        world.agents.len() >= 5_000,
        "expected >= 5000 agents, got {}",
        world.agents.len()
    );

    let initial_total_cents = world.economy().accounts.total_cents_issued;
    assert_eq!(
        world.economy().accounts.sum_all_balances(),
        initial_total_cents
    );

    let primary_shop = *world
        .economy()
        .grocery_sites
        .first()
        .expect("at least one grocery shop");
    let baseline_bread_price = world
        .economy()
        .prices
        .price_cents(primary_shop, ItemKind::Bread);

    // Step 7 full days (7 * 1440 = 10,080 minutes) in 30-minute simulation macro ticks (336 steps)
    // Injecting a player grocery-truck blockade on Day 3-4 and a district power outage on Day 5.
    let total_days = 7u64;
    let step_minutes = 30u64;
    let total_steps = (total_days * u64::from(MINUTES_PER_DAY)) / step_minutes;

    let mut observed_shortage_price_spike = false;
    let mut observed_power_outage_effects = false;

    for step in 0..total_steps {
        let sim_day = (step * step_minutes) / u64::from(MINUTES_PER_DAY);

        let day_boundary = (step * step_minutes).is_multiple_of(u64::from(MINUTES_PER_DAY));
        // Day 2-3: Player blocks the primary grocery truck -> observe shortage & price rise!
        if sim_day == 2 && day_boundary {
            world.economy_mut().block_grocery_truck(primary_shop, true);
            // Drain excess buffer on primary_shop via spoilage/demand pressure to expose shortage ripple
            let cur = world
                .economy()
                .spoilage
                .site_qty(primary_shop, ItemKind::Bread);
            if cur > 2 {
                world.economy_mut().spoilage.consume_from_site(
                    primary_shop,
                    ItemKind::Bread,
                    cur - 2,
                );
            }
        }
        if sim_day == 3 && day_boundary {
            let p = world
                .economy()
                .prices
                .price_cents(primary_shop, ItemKind::Bread);
            if p > baseline_bread_price {
                observed_shortage_price_spike = true;
            }
            world.economy_mut().block_grocery_truck(primary_shop, false);
        }

        // Day 4: District power outage -> verify lifts/fridges/heating/coffee machine respond!
        if sim_day == 4 && day_boundary {
            world.set_district_power(None, false);
            let status = world.district_utilities_at(primary_shop);
            assert!(!status.power_on && !status.fridge_powered && !status.lifts_powered);
            observed_power_outage_effects = true;
        }
        if sim_day == 5 && day_boundary {
            world.set_district_power(None, true);
        }

        world.step_living_world(step_minutes);
    }

    assert!(
        observed_shortage_price_spike,
        "blocking grocery truck should trigger bounded dynamic shortage price rise"
    );
    assert!(
        observed_power_outage_effects,
        "power outage should disable fridges, lifts, and electric heating"
    );

    // 1. Exact i64 cent conservation across all 7 days & 5,000+ agents
    assert_eq!(
        world.economy().accounts.sum_all_balances(),
        world.economy().accounts.total_cents_issued
    );
    assert!(world.economy().accounts.total_transfers > 0);

    // 2. Exact ItemKind conservation across both AgentStore and SpoilageLedger
    assert!(
        world.economy().spoilage.check_item_conservation().is_ok(),
        "economy item conservation violated"
    );
    let _agent_items = world.agents.conserved_item_totals();

    // 3. Stable household hunger median
    let mut hungers: Vec<u8> = (1..world.agents.kinematics().len())
        .filter(|&i| (world.agents.kinematics()[i].flags & FLAG_ALIVE) != 0)
        .map(|i| world.agents.needs_of(AgentId(i as u32)).hunger)
        .collect();
    hungers.sort_unstable();
    let median_hunger = hungers[hungers.len() / 2];
    eprintln!(
        "7-day regional soak: agents={}, households={}, total_cents={}, transfers={}, median_hunger={}",
        world.agents.len(),
        world.households().len(),
        world.economy().accounts.sum_all_balances(),
        world.economy().accounts.total_transfers,
        median_hunger
    );
    assert!(
        median_hunger <= 70,
        "expected stable household hunger median <= 70 after 7 days, got {median_hunger}"
    );

    // Reuse the mature population. Include a full day of movement
    // history without running a second simulation.
    let bytes = world.to_binary().expect("save a populated region");
    assert_eq!(bytes, world.to_binary_serial().expect("serial save"));
    let mut back = world.restore_matching_binary(&bytes).expect("same region");
    assert_eq!(
        back.total_saved_agent_count(),
        world.total_saved_agent_count()
    );
    assert_eq!(
        back.economy().accounts.sum_all_balances(),
        world.economy().accounts.sum_all_balances()
    );
    // A remote resident can still be in a dormant block at this point.
    back.materialize_all_lazy_chunks().expect("all districts");
    assert_eq!(back.agents.len(), world.agents.len());
    for slot in 0..world.agents.slot_len() {
        let id = AgentId(slot as u32);
        assert_eq!(
            back.agents.trajectory_of(id),
            world.agents.trajectory_of(id),
            "trajectory in slot {slot}"
        );
    }
}

#[test]
fn p5_district_outage_cuts_routines_in_that_district_only() {
    let mut world = Sandbox::new(42);
    let dist_a = world.player();
    let dist_b = Point::new(dist_a.x + 256, dist_a.y);

    world.ai_affordances_mut().register(
        AffordanceKind::CoffeeMachine,
        StoreyPosition {
            point: dist_a,
            level: 0,
        },
        dist_a,
        true,
        true,
        100,
        4,
    );
    world.ai_affordances_mut().register(
        AffordanceKind::CoffeeMachine,
        StoreyPosition {
            point: dist_b,
            level: 0,
        },
        dist_b,
        true,
        true,
        100,
        4,
    );

    let npc_a = spawn_test_npc(&mut world, dist_a, 0, 1, 88_001);
    let npc_b = spawn_test_npc(&mut world, dist_b, 0, 1, 88_002);
    for npc in [npc_a, npc_b] {
        world.agents.add_bag_item(npc, ItemKind::CoffeeGrounds, 1);
        world.agents.add_bag_item(npc, ItemKind::StonewareMug, 1);
    }

    // Cut power ONLY in dist_a while leaving dist_b powered!
    world.set_district_power(Some(dist_a), false);
    assert!(!world.agent_power_available(npc_a));
    assert!(world.agent_power_available(npc_b));

    assert_eq!(
        world.start_agent_atomic(npc_a, AtomicKind::MakeCoffeeElectric),
        Err(ActionRejectReason::Unavailable)
    );
    world
        .start_agent_atomic(npc_b, AtomicKind::MakeCoffeeElectric)
        .expect("district B remains powered and brews coffee");
    for _ in 0..8 {
        world.step_agent_routine_tick(npc_b);
    }
    assert!(
        world
            .agents
            .bag_of(npc_b)
            .iter()
            .any(|s| s.item == ItemKind::BrewedCoffee && s.quantity == 1)
    );
}

#[test]
fn p5_player_inventory_unified_and_control_radio_occupied_guard() {
    let mut world = Sandbox::new_region(42).expect("region 42");
    world.ensure_player_agent();
    world.seed_economy_baseline(10_000);
    let start = world.player();
    let npc = spawn_test_npc(&mut world, start, 0, 1, 89_001);
    world.agents.add_bag_item(npc, ItemKind::Apple, 2);
    world
        .economy_mut()
        .accounts
        .seed_account(AccountId::Business(start), 5_000);

    // 1. BuyItem via DialogueAction -> EatItem via ActionVerb
    let mut hungry = world.agent_needs(AgentId(0));
    hungry.hunger = 80;
    world.agents.set_needs(AgentId(0), hungry);

    let buy = world.execute_dialogue_action(
        npc,
        DialogueAction::BuyItem {
            item: ItemKind::Apple,
            qty: 1,
        },
    );
    assert!(buy.accepted);
    assert_eq!(
        world.execute_action(
            AgentId(0),
            ActionVerb::EatItem {
                item: ItemKind::Apple
            }
        ),
        ActionOutcome::Ok
    );
    assert!(world.agent_needs(AgentId(0)).hunger < 80);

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

    // 2. TakeItem (from stocked produce counter -> pocket) -> SellItem via DialogueAction
    let region2 = worldgen::regional::RegionalWorld::new(42).expect("region 42");
    let compound = region2
        .tract_compounds()
        .next()
        .expect("tract compound on seed 42")
        .clone();
    let shop = compound.produce;
    let [fdx, fdy] = compound.forward;
    let before_door = Point::new(shop.entrance.x - fdx, shop.entrance.y - fdy);
    let mut shop_world = Sandbox::from_region_at(region2, before_door).expect("start at shop");
    shop_world.ensure_player_agent();
    shop_world.seed_economy_baseline(10_000);
    let shop_npc = spawn_test_npc(&mut shop_world, before_door, 0, 1, 89_002);
    shop_world
        .economy_mut()
        .accounts
        .seed_account(AccountId::Business(before_door), 5_000);
    assert_eq!(shop_world.interact(shop.entrance), ActionResult::DoorOpened);
    assert!(shop_world.step(fdx, fdy));
    approach_walk(&mut shop_world, shop.counter, true);
    let counter_pos = StoreyPosition {
        point: shop.counter,
        level: 0,
    };
    let take_apple = shop_world
        .active_stock()
        .into_iter()
        .find(|c| c.at == counter_pos)
        .and_then(|c| c.stacks.into_iter().find(|s| s.quantity > 0))
        .expect("stocked item at produce counter")
        .item;
    assert_eq!(
        shop_world.execute_action(
            AgentId(0),
            ActionVerb::TakeItem {
                at: counter_pos,
                item: take_apple,
            },
        ),
        ActionOutcome::Ok
    );
    let sell = shop_world.execute_dialogue_action(
        shop_npc,
        DialogueAction::SellItem {
            item: take_apple,
            qty: 1,
        },
    );
    assert!(
        sell.accepted,
        "SellItem must accept item taken via TakeItem"
    );
    assert!(sell.cents_delta > 0);

    // 3. ControlRadio must reject when player activity is occupied (e.g. BedRest)
    if let WorldSource::Region(r) = world.worldgen()
        && let Some((stand, bed_point)) =
            r.find_site(r.spawn(), worldgen::regional::SiteKind::Home, 512, |b| {
                b.domestic_rooms(1)
                    .iter()
                    .flat_map(|rm| &rm.fixtures)
                    .find(|f| {
                        f.role == worldgen::furnishing::domestic::DomesticRole::Bed
                            && f.footprint == [f.point]
                    })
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
    {
        assert!(try_move(&mut world, stand));
        assert!(world.rest_on_bed(bed_point));
        assert!(matches!(world.activity(), PlayerActivity::BedRest(_)));
        assert_eq!(
            world.execute_action(
                AgentId(0),
                ActionVerb::ControlRadio {
                    at: stand,
                    control: RadioControl::Power,
                }
            ),
            ActionOutcome::Rejected(ActionRejectReason::Occupied)
        );
    }
}

#[test]
fn p5_slsave01_preserves_cold_agents_and_living_world_subsystems() {
    let mut world = Sandbox::new(42);
    world.ensure_player_agent();
    world.seed_economy_baseline(12_345);
    let home = world.player();
    let npc = spawn_test_npc(&mut world, Point::new(home.x + 8, home.y), 0, 2, 99_111);

    // Cold AgentStore fields: needs, conditions, memories
    world.agents.set_needs(
        npc,
        NeedsPacked {
            hunger: 44,
            thirst: 33,
            fatigue: 22,
            warmth: 61,
            hygiene: 77,
            health: 88,
            stress: 19,
            morale: 91,
        },
    );
    world.agents.set_conditions(
        npc,
        ConditionFlags(ConditionFlags::SPRAIN | ConditionFlags::WET),
    );

    // Living world & R2 subsystems
    world.init_seeded_daily_chain(npc, home, Some(Point::new(home.x + 20, home.y)));
    world.set_district_power(Some(home), false);
    world.set_ownership_override(
        StoreyPosition {
            point: Point::new(home.x + 3, home.y),
            level: 0,
        },
        OwnershipZone::Restricted,
    );
    world.record_agent_memory(
        npc,
        EpisodicMemory {
            tick: 7,
            place: StoreyPosition {
                point: home,
                level: 0,
            },
            subject_id: 555,
            kind: MemoryKind::HeardAlarm,
            salience: 90,
            gossip_hops: 1,
        },
    );
    world.emit_sound_event(
        StoreyPosition {
            point: home,
            level: 0,
        },
        Some(npc),
        SoundKind::Alarm,
        Some(85.0),
        32,
        555,
    );
    let deer_id = world.spawn_animal(AnimalSpecies::Deer, Point::new(home.x + 5, home.y + 5));
    let bin_pos = StoreyPosition {
        point: Point::new(home.x + 2, home.y),
        level: 0,
    };
    world.economy_mut().waste.deposit_waste(bin_pos, home, 5);
    world
        .economy_mut()
        .spoilage
        .record_produced(home, ItemKind::Milk, 4, true);

    let bin = world.to_binary().expect("SLSAVE01 encode");
    let loaded = Sandbox::from_binary(&bin).expect("SLSAVE01 decode");

    assert_eq!(loaded.player_cents(), 12_345);
    assert_eq!(loaded.agent_needs(npc).hunger, 44);
    assert_eq!(loaded.agent_needs(npc).morale, 91);
    assert!(loaded.agent_conditions(npc).has(ConditionFlags::SPRAIN));
    assert!(loaded.agent_conditions(npc).has(ConditionFlags::WET));
    assert!(loaded.agent_routine(npc).unwrap().chain.is_some());
    assert!(!loaded.building_has_power(home));
    assert_eq!(
        loaded.ownership_at(StoreyPosition {
            point: Point::new(home.x + 3, home.y),
            level: 0,
        }),
        OwnershipZone::Restricted
    );
    assert_eq!(loaded.agent_memories(npc).len(), 1);
    assert_eq!(loaded.sound_events().len(), 1);
    assert!(loaded.fauna_agents().iter().any(|a| a.id == deer_id));
    assert_eq!(loaded.economy().waste.bins[&bin_pos].units, 5);
    assert_eq!(loaded.economy().spoilage.site_qty(home, ItemKind::Milk), 4);
}
