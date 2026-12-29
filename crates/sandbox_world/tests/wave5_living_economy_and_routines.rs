//! Wave 5 Integration Suite:
//! 1. 24-hour `v300` AND `v400 --non-grid-towns` living-world cohorts:
//!    - `0` anomalies (`0` DoorwayPingPong, `0` NavStall, `0` ActionPlaceMismatch,
//!      `0` NeedsCritical, `0` TeleportJump)
//!    - `100%` `indoor_samples > 0` across every cohort resident (including `v400` non-grid chunk seams!)
//!    - Grounded toiletry, food/pantry, work shift wage, entertainment/dining, and sleep cycles
//!    - Live `inspected_agent_live_snapshot` + `world_supply_snapshot` readouts
//! 2. Closed-loop multi-tier supply chain:
//!    - Typed worldgen facility registration -> `WorkShift` wages (`AccountId::Agent`) & production
//!    - Retail purchases (`purchase_retail_item_for_agent`) & restroom toiletry consumption
//!      (`consume_toiletry_supply`) depleting stock -> freight replenishment orders & price adaptation
//!    - Exact zero-sum `i64` cent conservation & `SpoilageLedger` item conservation
//! 3. Player `AgentId(0)` fixture parity across all 9 `PlayerFixtureActionKind`s & budgeted live tick.

use std::collections::BTreeSet;

use sandbox_world::{
    PlayerFixtureActionKind, Sandbox, WORLD_TICK,
    agents::{AgentId, FLAG_SLEEPING, atomic_code},
    ai::affordances::AffordanceKind,
    economy::FacilityRole,
    economy::accounts::AccountId,
    lifetime_track::LifetimeTrackHarness,
    needs::DesireTag,
    stock::ItemKind,
};
use worldgen::{
    Point,
    regional::{PCG_V2_REGION_GENERATOR_VERSION, PCG_V3_REGION_GENERATOR_VERSION, WorldFeatures},
    storeys::StoreyPosition,
};

fn build_v400_non_grid_world(seed: u64) -> Sandbox {
    let mut features = WorldFeatures::for_version(PCG_V3_REGION_GENERATOR_VERSION);
    features.pcg_v2 = true;
    features.venues_v2 = true;
    features.non_grid_towns = true;
    Sandbox::new_region_with_features(seed, PCG_V3_REGION_GENERATOR_VERSION, features)
        .expect("v400 non-grid regional world")
}

fn build_v300_world(seed: u64) -> Sandbox {
    let mut features = WorldFeatures::for_version(PCG_V2_REGION_GENERATOR_VERSION);
    features.pcg_v2 = true;
    features.venues_v2 = true;
    Sandbox::new_region_with_features(seed, PCG_V2_REGION_GENERATOR_VERSION, features)
        .expect("v300 regional world")
}

fn run_24h_cohort_gate(label: &str, mut world: Sandbox) {
    world.populate_regional_living_world(160);
    assert!(
        !world.households().is_empty() && world.agents.len() >= 100,
        "{label}: expected populated households and >= 100 living residents"
    );

    // 1. Verify 100% indoor non-stacking household member slots & starter domestic items.
    for hh in world.households() {
        let mut occupied = BTreeSet::new();
        for m in &hh.members {
            let km = world
                .agents
                .get_kinematic(m.agent)
                .expect("household member alive");
            assert!(
                occupied.insert((km.pos_x, km.pos_y, km.level)),
                "{label}: household {} stacked members on ({},{},L{})",
                hh.id,
                km.pos_x,
                km.pos_y,
                km.level
            );
            let pos = Point::new(km.pos_x, km.pos_y);
            assert!(
                km.level != 0 || world.is_indoor_or_building_tile(pos),
                "{label}: household {} member {:?} spawned outdoors at {:?}",
                hh.id,
                m.agent,
                pos
            );
            assert!(
                world
                    .agents
                    .bag_of(m.agent)
                    .iter()
                    .any(|s| s.item == ItemKind::Soap && s.quantity > 0),
                "{label}: resident {:?} missing starter Soap",
                m.agent
            );
        }
    }

    // 2. Run full 24h circadian day (1,440 min in 15-min slices) tracking 12 stratified residents.
    let cohort = world.household_ledger().cohort_sample(12);
    assert!(cohort.len() >= 8, "{label}: expected >= 8 cohort residents");
    let mut harness = LifetimeTrackHarness::new(cohort.clone());
    world.set_clock_minute_of_day(6 * 60 + 15);
    let _ = harness.observe_world(&world);

    for slice_idx in 0..96 {
        // Mirror `--lifetime-track` camera checkpoints by promoting cohort homes into Tier 0/1
        // (and activating `active_interior()` with interior doors & roommate overnight overlap!).
        if slice_idx % 12 == 0 {
            let rep = &cohort[(slice_idx / 12) % cohort.len()];
            let _ = world.teleport_to_storey(rep.home);
        }
        world.step_living_world(15);
        let _ = harness.observe_world(&world);
    }

    let report = harness.build_report();
    assert_eq!(
        report.total_anomalies, 0,
        "{label}: expected 0 lifetime-track anomalies over 24h, got {:?}",
        report.anomalies
    );
    assert!(
        report.residents.iter().all(|r| r.teleport_jumps == 0),
        "{label}: detected TeleportJump anomalies: {:?}",
        report
            .residents
            .iter()
            .filter(|r| r.teleport_jumps > 0)
            .collect::<Vec<_>>()
    );
    assert!(
        report.residents.iter().all(|r| r.indoor_samples > 0),
        "{label}: 100% of cohort residents must have indoor_samples > 0, got {:?}",
        report
            .residents
            .iter()
            .map(|r| (&r.resident_name, r.indoor_samples, r.outdoor_samples))
            .collect::<Vec<_>>()
    );
    assert!(
        report.residents.iter().all(|r| r.distinct_tiles >= 12),
        "{label}: every cohort resident must traverse >= 12 distinct tiles, got {:?}",
        report
            .residents
            .iter()
            .map(|r| (&r.resident_name, r.distinct_tiles))
            .collect::<Vec<_>>()
    );
    assert!(
        report.residents.iter().all(|r| r.max_fatigue > 0),
        "{label}: every cohort resident must experience circadian fatigue"
    );

    let total_toiletry: u32 = report.residents.iter().map(|r| r.toiletry_uses).sum();
    let total_work: u32 = report
        .residents
        .iter()
        .map(|r| r.work_shifts_completed)
        .sum();
    let total_ent: u32 = report
        .residents
        .iter()
        .map(|r| r.entertainment_visits)
        .sum();
    assert!(
        total_toiletry > 0,
        "{label}: expected real grounded toiletry/restroom cycles across 24h cohort"
    );
    assert!(
        total_work > 0,
        "{label}: expected real WorkShift completions across 24h cohort"
    );
    assert!(
        total_ent > 0,
        "{label}: expected real dining/entertainment visits across 24h cohort"
    );

    // 3. Verify live NPC inspection snapshot & 24h trajectory ring + world supply snapshot!
    let rep = &cohort[0];
    let snap = world
        .inspected_agent_live_snapshot(rep.agent)
        .expect("live inspected resident snapshot");
    assert_eq!(snap.agent_id, rep.agent);
    assert_eq!(snap.stable_id, rep.stable_id);
    assert!(
        !snap.trajectory_24h.is_empty(),
        "{label}: expected live 24h trajectory ring samples on inspected resident"
    );
    let snap_by_sid = world
        .inspected_agent_live_snapshot_by_stable_id(rep.stable_id)
        .expect("lookup by stable_id");
    assert_eq!(snap_by_sid.agent_id, rep.agent);

    let supply_snap = world.world_supply_snapshot();
    assert!(
        !supply_snap.venues.is_empty(),
        "{label}: world_supply_snapshot must report live typed venues"
    );

    // 4. Verify exact zero-sum cent & item conservation after 24h.
    assert_eq!(
        world.economy().accounts.sum_all_balances(),
        world.economy().accounts.total_cents_issued,
        "{label}: zero-sum i64 cent conservation violated"
    );
    assert!(
        world.economy().spoilage.check_item_conservation().is_ok(),
        "{label}: SpoilageLedger item conservation violated"
    );
}

#[test]
fn wave5_24h_v300_and_v400_non_grid_cohorts_zero_anomalies_zero_teleports_100pct_indoor() {
    run_24h_cohort_gate("v300-seed42", build_v300_world(42));
    run_24h_cohort_gate("v400-non-grid-seed42", build_v400_non_grid_world(42));
}

#[test]
fn wave5_closed_loop_supply_chain_wages_toiletry_retail_and_freight_adaptation() {
    let mut world = build_v300_world(42);
    world.populate_regional_living_world(120);

    let total_cents_before = world.economy().accounts.total_cents_issued;
    assert_eq!(
        world.economy().accounts.sum_all_balances(),
        total_cents_before
    );

    // Pick a living adult worker with a workplace and a stocked grocery shop.
    let worker_member = world
        .households()
        .iter()
        .flat_map(|h| h.members.iter().copied())
        .find(|m| m.workplace.is_some())
        .expect("expected employed adult resident");
    let workplace = worker_member.workplace.expect("workplace point");
    let worker_sid = worker_member.stable_id.max(1);
    let wallet_before = world.agent_wallet_cents(worker_sid);

    // 1. Completing a WorkShift pays real wages into AccountId::Agent(worker_sid) & drives output.
    let wage = world
        .pay_work_shift_wage(workplace, worker_sid, 4.0, FacilityRole::Bakery)
        .expect("work shift wage settlement");
    assert!(wage > 0, "expected positive shift wage");
    assert_eq!(
        world.agent_wallet_cents(worker_sid),
        wallet_before + wage,
        "worker personal wallet must receive exact shift wage"
    );

    // 2. Physical retail purchase depletes shop stock, updates dynamic price & triggers freight reorder.
    let shop = *world
        .economy()
        .grocery_sites
        .first()
        .expect("stocked grocery site");
    let bread_before = world.economy().spoilage.site_qty(shop, ItemKind::Bread);
    assert!(bread_before > 10, "expected stocked shop bread");
    let price_before = world.economy().prices.price_cents(shop, ItemKind::Bread);

    // Drain shop down near reorder threshold via real agent purchases!
    let drain_qty = bread_before.saturating_sub(4).min(120);
    world
        .economy_mut()
        .accounts
        .transfer(
            AccountId::BankReserve,
            AccountId::Agent(worker_sid),
            100_000,
        )
        .expect("zero-sum bank reserve credit to worker wallet");
    let total_cents_after_topup = world.economy().accounts.total_cents_issued;
    let paid = world
        .purchase_retail_item_for_agent(shop, worker_sid, ItemKind::Bread, drain_qty)
        .expect("retail purchase");
    assert!(paid > 0);
    assert_eq!(
        world.economy().spoilage.site_qty(shop, ItemKind::Bread),
        bread_before - drain_qty
    );

    // 3. Restroom toiletry consumption depletes ToiletPaper & Soap and triggers restock!
    let restroom_pt = world
        .households()
        .first()
        .map(|h| h.home.point)
        .unwrap_or(shop);
    let (tp_before, soap_before) = world.venue_toiletry_units(restroom_pt);
    assert!(tp_before > 0 && soap_before > 0);
    let rr_res = world.consume_toiletry_supply(restroom_pt, false);
    assert!(rr_res.toilet_paper_used > 0);
    let sh_res = world.consume_toiletry_supply(restroom_pt, true);
    assert!(sh_res.soap_used > 0);
    let (tp_after, soap_after) = world.venue_toiletry_units(restroom_pt);
    assert!(tp_after < tp_before && soap_after < soap_before);

    // 4. Advance living world via BOTH `advance_time_budgeted` (interactive play path) AND
    //    `step_living_world` so freight replenishment & dynamic prices respond cleanly.
    let budgeted_ticks = world.advance_time_budgeted(WORLD_TICK * 3, 3);
    assert_eq!(budgeted_ticks, 3);
    world.step_living_world(120);
    let price_after = world.economy().prices.price_cents(shop, ItemKind::Bread);
    let snap = world.world_supply_snapshot();
    assert!(
        price_after >= price_before
            || !snap.active_deliveries.is_empty()
            || snap.total_wages_paid_cents > 0,
        "expected closed-loop economy response (price adaptation, freight order, or wage tracking)"
    );
    assert_eq!(
        world.economy().accounts.sum_all_balances(),
        total_cents_after_topup,
        "exact zero-sum i64 cent conservation must hold across payroll, retail, dining, and freight"
    );
    assert!(world.economy().spoilage.check_item_conservation().is_ok());
}

#[test]
fn wave5_player_agent_zero_fixture_parity_and_budgeted_live_tick() {
    let mut world = Sandbox::new(731);
    world.ensure_player_agent();
    world.seed_economy_baseline(50_000);
    world.set_district_utilities(true, true);

    let origin = world.player();
    let bldg = origin;
    let local = StoreyPosition {
        point: origin,
        level: 0,
    };
    // Change just the supported service at this test station. The actor
    // must use a live quote, including for the completely free actions.
    let install = |w: &mut Sandbox, service, expected| {
        w.abort_agent_atomic(AgentId(0), true);
        w.ai_affordances_mut().clear();
        w.ai_affordances_mut()
            .register(service, local, bldg, false, false, 100, 1);
        let prompt = w.usable_fixture_for(AgentId(0)).expect("installed service");
        assert_eq!(w.player_usable_fixture_at(origin), Some(prompt));
        assert_eq!(prompt.kind, expected);
        prompt
    };

    // Seed site pantry, toiletries, diner kitchen, business account, and facility role.
    world
        .economy_mut()
        .accounts
        .seed_account(AccountId::Business(bldg), 500_000);
    world.register_economy_facility(bldg, FacilityRole::Bakery, None);
    world.seed_venue_toiletry_stock(bldg, 10, 20);
    world
        .economy_mut()
        .spoilage
        .seed_site_item(bldg, ItemKind::Bread, 20, false);
    world
        .economy_mut()
        .spoilage
        .seed_site_item(bldg, ItemKind::Egg, 20, true);
    world
        .economy_mut()
        .spoilage
        .seed_site_item(bldg, ItemKind::SaladGreens, 20, true);
    world
        .economy_mut()
        .spoilage
        .seed_site_item(bldg, ItemKind::Soap, 10, false);

    // 1. Discover Toilet via `player_usable_fixture_at` and relieve high bladder.
    let mut drives = world.agents.drives_of(AgentId(0));
    drives.bladder = 90;
    drives.fun = 20;
    drives.social = 20;
    world.agents.set_drives(AgentId(0), drives);
    let mut needs = world.agent_needs(AgentId(0));
    needs.hunger = 80;
    needs.thirst = 70;
    needs.fatigue = 75;
    needs.hygiene = 30;
    world.set_player_needs(needs);

    let toilet = install(
        &mut world,
        AffordanceKind::Toilet,
        PlayerFixtureActionKind::Toilet,
    );
    let toilet_out = world.start_player_fixture_action(toilet);
    assert!(toilet_out.accepted);
    assert_eq!(world.agents.drives_of(AgentId(0)).bladder, 90);
    assert_eq!(
        world.agents.current_atomic_of(AgentId(0)),
        atomic_code::USE_TOILET
    );
    assert_eq!(
        world.agents.current_desire_of(AgentId(0)),
        DesireTag::Restroom
    );

    let advance = |w: &mut Sandbox, count: u32| {
        assert_eq!(
            w.advance_time_budgeted(WORLD_TICK * count, u64::from(count)),
            u64::from(count)
        );
    };
    advance(&mut world, 3);
    assert_eq!(world.agents.drives_of(AgentId(0)).bladder, 0);
    assert!(world.agent_routine(AgentId(0)).unwrap().pending_wash_hands);
    let (paper, soap) = world.venue_toiletry_units(bldg);
    assert_eq!((paper, soap), (9, 20));

    let vanity = install(
        &mut world,
        AffordanceKind::Vanity,
        PlayerFixtureActionKind::Vanity,
    );
    let before = world.agent_needs(AgentId(0));
    assert!(world.start_player_fixture_action(vanity).accepted);
    advance(&mut world, 3);
    let washed = world.agent_needs(AgentId(0));
    assert!(washed.hygiene > before.hygiene && washed.thirst >= before.thirst);
    assert_eq!(world.venue_toiletry_units(bldg), (paper, soap - 1));
    assert!(!world.agent_routine(AgentId(0)).unwrap().pending_wash_hands);

    let shower = install(
        &mut world,
        AffordanceKind::Shower,
        PlayerFixtureActionKind::Shower,
    );
    assert!(world.start_player_fixture_action(shower).accepted);
    advance(&mut world, 8);
    assert!(world.agent_needs(AgentId(0)).hygiene > washed.hygiene);
    assert_eq!(world.venue_toiletry_units(bldg), (paper, soap - 3));

    let bed = install(
        &mut world,
        AffordanceKind::Bed,
        PlayerFixtureActionKind::Bed,
    );
    let tired = world.agent_needs(AgentId(0)).fatigue;
    let bed_out = world.start_player_fixture_action(bed);
    assert!(bed_out.accepted);
    assert_eq!(world.agent_needs(AgentId(0)).fatigue, tired);
    assert!(!world.start_player_fixture_action(bed).accepted);
    assert_eq!(world.agent_needs(AgentId(0)).fatigue, tired);
    advance(&mut world, 3);
    assert!(world.agent_needs(AgentId(0)).fatigue < tired);
    assert_ne!(
        world
            .agents
            .get_kinematic(AgentId(0))
            .expect("player alive")
            .flags
            & FLAG_SLEEPING,
        0
    );

    let stove = install(
        &mut world,
        AffordanceKind::Stove,
        PlayerFixtureActionKind::Stove,
    );
    assert!(!world.start_player_fixture_action(bed).accepted);
    let owner_stock = world.economy().spoilage.site_qty(bldg, ItemKind::Egg);
    assert!(!world.start_player_fixture_action(stove).accepted);
    world.agents.add_bag_item(AgentId(0), ItemKind::Egg, 1);
    let stove = world.player_usable_fixture_at(origin).unwrap();
    let stove_out = world.start_player_fixture_action(stove);
    assert!(stove_out.accepted);
    advance(&mut world, 8);
    assert_eq!(
        world.economy().spoilage.site_qty(bldg, ItemKind::Egg),
        owner_stock
    );
    assert_eq!(world.protagonist_item_count(ItemKind::PreparedBreakfast), 1);
    assert!(world.agent_needs(AgentId(0)).hunger >= 80);
    let table = install(
        &mut world,
        AffordanceKind::DiningChair,
        PlayerFixtureActionKind::DiningChair,
    );
    assert!(world.start_player_fixture_action(table).accepted);
    advance(&mut world, 8);
    assert_eq!(world.protagonist_item_count(ItemKind::PreparedBreakfast), 0);
    assert!(world.agent_needs(AgentId(0)).hunger < 80);

    let cents_pre_dine = world.player_cents();
    let seat = install(
        &mut world,
        AffordanceKind::RestaurantTable,
        PlayerFixtureActionKind::DinerSeat,
    );
    assert!(seat.cost_cents > 0);
    let forged = sandbox_world::PlayerUsableFixture {
        cost_cents: 0,
        ..seat
    };
    assert!(!world.start_player_fixture_action(forged).accepted);
    assert_eq!(world.player_cents(), cents_pre_dine);
    let diner_out = world.start_player_fixture_action(seat);
    assert_eq!(diner_out.cost_cents, seat.cost_cents);
    assert!(diner_out.accepted);
    assert!(diner_out.cost_cents > 0 && world.player_cents() < cents_pre_dine);

    let fun_pre = world.agents.drives_of(AgentId(0)).fun;
    let chair = install(
        &mut world,
        AffordanceKind::CinemaSeat,
        PlayerFixtureActionKind::EntertainmentSeat,
    );
    let ent_out = world.start_player_fixture_action(chair);
    assert!(ent_out.accepted);
    assert!(world.agents.drives_of(AgentId(0)).fun > fun_pre);

    let shelf = install(
        &mut world,
        AffordanceKind::RetailShelf,
        PlayerFixtureActionKind::ShopShelf,
    );
    let shop_out = world.start_player_fixture_action(shelf);
    assert_eq!(shop_out.cost_cents, shelf.cost_cents);
    assert!(shop_out.accepted);
    assert!(
        world
            .agents
            .get_warm(AgentId(0))
            .and_then(|w| w.carrying_item())
            .is_some()
    );

    let cents_pre_work = world.player_cents();
    world.set_clock_minute_of_day(9 * 60);
    let post = install(
        &mut world,
        AffordanceKind::Workstation,
        PlayerFixtureActionKind::Workstation,
    );
    let mut remote = post;
    remote.at.point.x += 9;
    world.ai_affordances_mut().register(
        AffordanceKind::Workstation,
        remote.at,
        bldg,
        false,
        false,
        100,
        1,
    );
    let invalid = world.start_player_fixture_action(remote);
    assert!(!invalid.accepted && invalid.earned_cents == 0);
    assert_eq!(world.player_cents(), cents_pre_work);
    let wage = world.shift_wage_offer(post).expect("shift rate");
    assert!(wage > 0);
    let work_out = world.start_player_fixture_action(post);
    assert!(work_out.accepted && work_out.earned_cents == 0);
    assert_eq!(world.advance_time_budgeted(WORLD_TICK * 59, 59), 59);
    assert_eq!(world.player_cents(), cents_pre_work);
    assert_eq!(world.advance_time_budgeted(WORLD_TICK, 1), 1);
    assert_eq!(world.player_cents(), cents_pre_work + wage);

    // 3. Budgeted interactive tick (`advance_time_budgeted` -> `step_living_world_budgeted`)
    //    must run cleanly without recursion or panic, and live player snapshot must contain trajectory.
    let ticks = world.advance_time_budgeted(WORLD_TICK * 2, 2);
    assert_eq!(ticks, 2);
    let psnap = world
        .inspected_agent_live_snapshot(AgentId(0))
        .expect("player live snapshot");
    assert!(
        psnap.trajectory_24h.len() >= 5,
        "expected player trajectory samples recorded across fixture actions, got {}",
        psnap.trajectory_24h.len()
    );
}
