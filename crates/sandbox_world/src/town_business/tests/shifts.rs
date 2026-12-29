use super::*;
use crate::WORLD_TICK;
use worldgen::{NonGridFixtureKind, regional::town_interior::TownDepartment as Dept};

type Fixtures = Arc<NonGridInteriorFixtures>;

fn machine(fx: &NonGridInteriorFixtures, level: i8) -> Option<Point> {
    let floor = fx.floor(level)?;
    floor
        .fixtures
        .iter()
        .find(|f| {
            f.kind == NonGridFixtureKind::Workstation
                && floor.fitting_department(fx.role, f) == Some(Dept::Workshop)
        })
        .map(|f| f.point)
}

fn arrive(
    seed: u64,
    role: FacilityRole,
    level: i8,
) -> (Sandbox, Fixtures, crate::PlayerUsableFixture) {
    let mut w = actor_in_town(seed);
    w.set_clock_minute_of_day(9 * 60);
    let fx = enter_matching(
        &mut w,
        |r| r == Role::WorkshopIndustrial,
        |w, fx| w.town_tenant(fx) == Some(role) && machine(fx, level).is_some(),
    );
    let post = worldgen::storeys::StoreyPosition {
        point: machine(&fx, level).expect("installed machine"),
        level,
    };
    let inspection = w.player_usable_fixture_at_storey(post).expect("floor plan");
    if level > 0 {
        let before = w.player_cents();
        assert_eq!(w.shift_wage_offer(inspection), None);
        assert!(!w.start_player_fixture_action(inspection).accepted);
        assert_eq!(w.player_cents(), before);
        assert!(w.work_session_at(fx.door, post).is_none());
    }
    for _ in 0..level {
        walk(&mut w, fx.stair_tile);
        assert!(w.use_stairs(true));
    }
    walk(&mut w, post.point);
    let prompt = w.player_usable_fixture_at(w.player()).expect("offer");
    assert_eq!(inspection, prompt);
    assert_eq!(
        (
            prompt.kind,
            prompt.at.point,
            prompt.at.level,
            prompt.building
        ),
        (
            match role {
                FacilityRole::SanitationDepot => Action::CleanRestroom,
                FacilityRole::UtilityPlant => Action::RepairUtility,
                _ => Action::Workstation,
            },
            w.player(),
            level,
            fx.door
        )
    );
    (w, fx, prompt)
}

#[test]
fn a_working_hour_on_the_installed_machine_survives_both_saves_and_pays_once() {
    use FacilityRole::*;
    for (seed, role, level) in [
        (42, Bakery, 0),
        (573114, Factory, 1),
        (99173, TextileApparelWorks, 0),
        (42, Mill, 1),
        (573114, SoapPaperWorks, 0),
        (99173, Dairy, 1),
    ] {
        let (mut w, fx, prompt) = arrive(seed, role, level);
        let site = fx.door;
        let line = role.production_line().expect("producer");
        let wage = role.hourly_wage_cents();
        assert_eq!(w.shift_wage_offer(prompt), Some(wage));
        let cash = w.player_cents();
        let count = |w: &Sandbox, item| w.economy.spoilage.site_qty(site, item);
        let before: Vec<_> = line.outputs().map(|(i, n)| (i, n, count(&w, i))).collect();
        let inputs: Vec<_> = line
            .inputs
            .iter()
            .map(|s| s.to_item_kind())
            .map(|i| (i, count(&w, i)))
            .collect();
        let _ = w.drain_interaction_fx().count();
        let outcome = w.start_player_fixture_action(prompt);
        assert_eq!(
            w.drain_interaction_fx().count(),
            0,
            "no handoff at clock-in"
        );
        assert!(outcome.accepted, "{role:?} {prompt:?}, {outcome:?}");
        assert_eq!(outcome.earned_cents, 0);
        assert!(!w.start_player_fixture_action(prompt).accepted);
        let session = |w: &Sandbox| w.work_session_at(site, prompt.at);
        let working = session(&w).expect("active machine");
        assert_eq!(
            (working.role, working.total_ticks, working.worker),
            (role, 60, w.active_protagonist_id())
        );
        assert_eq!(working.remaining_ticks, 60);
        w.advance_time(WORLD_TICK * 23);
        assert_eq!(session(&w).expect("after 23 min").remaining_ticks, 37);
        let saved = w.to_json().expect("json");
        let a = w.restore_matching_json(&saved).expect("resume job");
        assert!(
            a.to_json().expect("re-save the staffed shop") == saved,
            "{seed} {role:?} lost live state"
        );
        let b = w
            .restore_matching_binary(&w.to_binary().expect("binary"))
            .expect("resume job");
        for (i, mut sim) in [w, a, b].into_iter().enumerate() {
            assert_eq!(session(&sim).expect("loaded").remaining_ticks, 37);
            for _ in 0..36 {
                sim.advance_time(WORLD_TICK);
            }
            assert_eq!(session(&sim).expect("before last tick").remaining_ticks, 1);
            assert_eq!(sim.player_cents(), cash);
            assert_eq!(sim.economy.production.factories[&site].total_produced, 0);
            sim.advance_time(WORLD_TICK);
            assert!(session(&sim).is_none() && sim.player_active_fixture_action().is_none());
            assert_eq!(
                sim.drain_interaction_fx()
                    .filter(|ev| i64::from(ev.cents_delta) == wage)
                    .count(),
                1
            );
            let factory = &sim.economy.production.factories[&site];
            let lots = role.default_base_units_per_day() / 8 / 4;
            assert_eq!(
                factory.total_produced,
                u64::from(lots) * 4,
                "{seed} {role:?} {i}"
            );
            for &(item, n, have) in &before {
                assert_eq!(
                    count(&sim, item),
                    have + n * lots,
                    "{seed} {item:?} {role:?}"
                );
            }
            for &(item, have) in &inputs {
                assert_eq!(count(&sim, item), have - lots);
            }
            inspect_bins(&sim, &fx, role);
            sim.advance_time(WORLD_TICK * 4);
            assert_eq!(sim.player_cents(), cash + wage);
            assert_eq!(sim.economy.production.total_wages_paid_cents, wage);
            assert!(sim.economy.spoilage.check_item_conservation().is_ok());
        }
        eprintln!(
            "{seed} {role:?} level {level} at {site:?} produced {before:?} one hour {wage} cents"
        );
    }
}

#[test]
fn leaving_work_or_losing_claim_materials_or_services_cancels_payroll() {
    let (mut w, fx, prompt) = arrive(573114, FacilityRole::Bakery, 0);
    let site = fx.door;
    let cash = w.player_cents();
    let player = w.active_protagonist_id();
    let line = FacilityRole::Bakery.production_line().expect("oven");
    let before = w.economy.spoilage.site_qty(site, line.product);
    let job = w.start_player_fixture_action(prompt);
    assert!(job.accepted, "{prompt:?} {job:?}");
    w.advance_time(WORLD_TICK * 14);
    let saved = w.to_binary().expect("save");
    for reason in ["walk", "closed", "power", "water", "inputs", "claim"] {
        let mut sim = w.restore_matching_binary(&saved).expect("reload");
        match reason {
            "walk" => {
                let destination = if sim.player() == fx.entry {
                    fx.stair_tile
                } else {
                    fx.entry
                };
                walk(&mut sim, destination);
            }
            "closed" => {
                sim.economy
                    .venue_demand
                    .venues
                    .get_mut(&site)
                    .expect("premises")
                    .manual_closed = true
            }
            "power" => sim.set_district_power(None, false),
            "water" => sim.set_district_water(None, false),
            "inputs" => {
                sim.economy
                    .spoilage
                    .consume_from_site(site, ItemKind::CornGrain, u16::MAX);
            }
            _ => {
                let id = sim
                    .agent_routine(player)
                    .expect("actor")
                    .claimed_affordance
                    .expect("lease");
                sim.ai_state
                    .affordances
                    .get_mut(id)
                    .expect("ad")
                    .release(player);
            }
        }
        sim.advance_time(WORLD_TICK);
        assert!(sim.player_active_fixture_action().is_none(), "{reason}");
        assert!(sim.work_session_at(site, prompt.at).is_none());
        if reason != "claim" && reason != "walk" {
            assert!(
                !sim.start_player_fixture_action(prompt).accepted,
                "{reason}"
            );
        }
        sim.set_district_utilities(true, true);
        sim.advance_time(WORLD_TICK * 60);
        assert_eq!(sim.player_cents(), cash);
        assert_eq!(sim.economy.spoilage.site_qty(site, line.product), before);
        assert_eq!(sim.economy.production.total_wages_paid_cents, 0);
    }
}

#[test]
fn shift_pay_follows_the_worker_through_a_controller_change_and_a_market_reprice() {
    use crate::agents::AgentKinematic;
    let role = FacilityRole::Bakery;
    let (mut w, fx, prompt) = arrive(42, role, 0);
    let post = prompt.at;
    let a = w.active_protagonist_id();
    let payee = w.protagonist_account_id();
    let balance = w.player_cents();
    let quoted = w.shift_wage_offer(prompt).expect("wage");
    let other = w
        .agents
        .spawn(
            AgentKinematic {
                pos_x: fx.entry.x,
                pos_y: fx.entry.y,
                ..AgentKinematic::default()
            },
            crate::agents::AgentWarm {
                stable_id: 87_311,
                age_years: 30,
                ..Default::default()
            },
        )
        .expect("colleague");
    assert!(w.start_player_fixture_action(prompt).accepted);
    w.advance_time(WORLD_TICK * 7);
    w.set_active_protagonist(other)
        .expect("walk another character");
    assert_ne!(payee, w.protagonist_account_id());
    w.economy
        .labor_market
        .facility_wage_bps
        .insert(fx.door, 14_500);
    assert_ne!(w.hourly_rate_cents(fx.door, role), quoted);
    w.advance_time(WORLD_TICK * 29);
    let mut w = w
        .restore_matching_json(&w.to_json().expect("save both actors"))
        .expect("load shift");
    let job = w.agent_work_session(a).expect("actor is still working");
    assert_eq!(
        (job.post, job.wage_cents, job.remaining_ticks),
        (post, quoted, 24)
    );
    w.set_active_protagonist(a).expect("switch back");
    assert_eq!(w.agent_work_session(a), Some(job));
    w.advance_time(WORLD_TICK * 23);
    assert_eq!(w.player_cents(), balance);
    w.advance_time(WORLD_TICK * 3);
    assert_eq!(w.player_cents(), balance + quoted);
    assert!(w.agent_work_session(a).is_none());
    let renewal = w.player_usable_fixture_at(w.player()).expect("next shift");
    assert_eq!(
        w.shift_wage_offer(renewal),
        Some(w.hourly_rate_cents(fx.door, role))
    );
    assert_eq!(w.economy.production.total_shift_hours_logged, 1.0);
}

#[test]
fn maintenance_requires_a_live_fault_or_dirt_and_finishes_at_the_actual_control() {
    use FacilityRole::{SanitationDepot, UtilityPlant};
    for (seed, role, level) in [
        (42, UtilityPlant, 0),
        (573114, SanitationDepot, 0),
        (99173, UtilityPlant, 1),
    ] {
        let (mut w, fx, stale) = arrive(seed, role, level);
        let site = fx.door;
        let dirty = role == SanitationDepot;
        if dirty {
            w.seed_venue_toiletry_stock(site, 24, 32);
        }
        assert!(!w.start_player_fixture_action(stale).accepted);
        if dirty {
            for _ in 0..24 {
                w.consume_toiletry_supply(site, false);
            }
            assert!(w.dirty_restrooms().contains(&site));
        } else {
            w.set_district_power(Some(site), false);
        }
        let needed = |w: &Sandbox| {
            if dirty {
                w.restroom_cleanliness_at(site) < 1.
            } else {
                !w.building_has_power(site)
            }
        };
        assert!(needed(&w));
        let job = w.player_usable_fixture_at(w.player()).expect("job");
        let wage = w
            .shift_wage_offer(job)
            .unwrap_or_else(|| panic!("no offer {job:?}"));
        let cash = w.player_cents();
        let outcome = w.start_player_fixture_action(job);
        assert!(outcome.accepted && outcome.earned_cents == 0, "{outcome:?}");
        w.advance_time(WORLD_TICK * 59);
        assert!(needed(&w));
        assert_eq!(w.player_cents(), cash);
        w.advance_time(WORLD_TICK);
        assert!(!needed(&w));
        assert_eq!(w.player_cents(), cash + wage);
        let staff = w
            .agent_routine(w.active_protagonist_id())
            .expect("worker routine");
        assert_eq!(staff.restrooms_cleaned, if dirty { 1 } else { 0 });
        assert_eq!(staff.utilities_repaired, if dirty { 0 } else { 1 });
        let post = w.player_usable_fixture_at(w.player()).expect("post");
        assert!(
            w.shift_wage_offer(post).is_none(),
            "repeat offer at {site:?}"
        );
    }
}

#[test]
fn wages_are_funded_before_work_and_a_cancelled_loan_returns_to_both_sources() {
    use crate::economy::AccountId::{BankReserve, Business, Municipality, Payroll};
    let (mut w, fx, prompt) = arrive(42, FacilityRole::Bakery, 0);
    let business = Business(fx.door);
    let worker = w.active_protagonist_id();
    let held = Payroll(w.economy_agent_id(worker));
    let quote = w.shift_wage_offer(prompt).expect("pay");
    let cash = w.player_cents();
    // Transfer every cent except 37, with insufficient operating credit.
    let ledger = &mut w.economy.accounts;
    let spare = ledger.balance(business) - 37;
    ledger
        .transfer(business, Municipality, spare)
        .expect("order");
    let reserve = ledger.balance(BankReserve);
    if reserve > 0 {
        ledger
            .transfer(BankReserve, Municipality, reserve)
            .expect("loan");
    }
    assert!(w.shift_wage_offer(prompt).is_none());
    assert!(!w.start_player_fixture_action(prompt).accepted);
    let ledger = &mut w.economy.accounts;
    ledger
        .transfer(Municipality, BankReserve, quote - 37)
        .expect("deposit");
    let original = ledger.balances.clone();
    let issued = ledger.total_cents_issued;
    assert!(w.start_player_fixture_action(prompt).accepted);
    assert_eq!(w.economy.accounts.balance(held), quote);
    assert_eq!(w.economy.accounts.balance(business), 0);
    assert_eq!(w.economy.accounts.balance(BankReserve), 0);
    assert!(!w.start_player_fixture_action(prompt).accepted);
    assert_eq!(w.player_cents(), cash);
    assert_eq!(w.economy.accounts.sum_all_balances(), issued);
    let mut stopped = w
        .restore_matching_binary(&w.to_binary().expect("save"))
        .expect("reload");
    assert!(stopped.abort_agent_atomic(worker, true));
    assert_eq!(stopped.economy.accounts.balances, original);
    assert!(!stopped.abort_agent_atomic(worker, true));
    let mut done = w
        .restore_matching_json(&w.to_json().expect("save"))
        .expect("reload");
    done.advance_time(WORLD_TICK * 60);
    assert_eq!(done.player_cents(), cash + quote);
    assert!(!done.economy.accounts.balances.contains_key(&held));
    assert_eq!(done.economy.accounts.sum_all_balances(), issued);
    assert_eq!(done.economy.accounts.total_cents_issued, issued);
    assert!(done.shift_wage_offer(prompt).is_none());
}

fn inspect_bins(w: &Sandbox, fx: &Fixtures, role: FacilityRole) {
    use crate::town_business::WorkshopCapacity;
    use worldgen::regional::town_interior::BenchUse;
    let line = role.production_line().expect("line");
    let capacity = WorkshopCapacity::survey(fx).expect("measured shop");
    let stock = w.town_stock(fx);
    assert_eq!(
        w.economy.production.factories[&fx.door].workshop,
        Some(capacity)
    );
    assert_eq!(
        stock.shelves.len(),
        usize::from(capacity.intake + capacity.packing + capacity.racks)
    );
    assert!(stock.reserve.is_empty(), "{role:?} {:?}", stock.reserve);
    assert!(stock.shelves.iter().all(|r| !r.public));
    for shelf in &stock.shelves {
        let floor = fx.floor(shelf.at.level).expect("installed floor");
        let area = floor.bench_use(shelf.at.point);
        let slots: BTreeMap<_, _> = shelf.facings().collect();
        assert_eq!(slots.len(), shelf.facings().count(), "overlap");
        for (&slot, &item) in &slots {
            assert!(slot < if area.is_some() { 18 } else { 72 });
            match area {
                None => {}
                Some(BenchUse::Intake) => {
                    assert!(line.inputs.iter().any(|s| s.to_item_kind() == item))
                }
                Some(BenchUse::Packing) => assert!(line.outputs().any(|(i, _)| i == item)),
                _ => panic!("machine cannot also store goods"),
            }
        }
    }
    ledger_matches_displays(w, fx);
}

#[test]
fn fitted_bins_cap_opening_stock_production_and_a_partial_lorry_after_reload() {
    use crate::economy::{AccountId, SupplySkuFamily as S};
    let role = FacilityRole::Bakery;
    let (mut w, fx, prompt) = arrive(42, role, 0);
    let site = fx.door;
    let line = role.production_line().expect("oven");
    let bins = w.economy.production.factories[&site]
        .workshop
        .expect("fitted");
    let input = ItemKind::CornGrain;
    let output = ItemKind::Bread;
    let cases = |w: &Sandbox, item| w.economy.spoilage.site_qty(site, item);
    let target = bins.target(role, S::Flour).expect("grain");
    assert_eq!(cases(&w, input), target);
    assert!(target > 16 && target <= bins.limit(line, input));
    let max = bins.limit(line, output);
    assert!(max > 4);
    assert!(
        w.maybe_enqueue_replenishment(site, role, S::Flour)
            .is_none()
    );
    w.economy
        .spoilage
        .record_produced(site, output, max - 3, false);
    assert!(!w.start_player_fixture_action(prompt).accepted);
    assert_eq!(w.economy.spoilage.consume_from_site(site, output, 1), 1);
    assert!(w.start_player_fixture_action(prompt).accepted);
    w.advance_time(WORLD_TICK * 60);
    assert_eq!(cases(&w, output), max);
    assert_eq!(cases(&w, input), target - 1);
    assert!(!w.start_player_fixture_action(prompt).accepted);
    w.economy.spoilage.consume_from_site(site, input, u16::MAX);
    w.open_town_business(&fx);
    assert_eq!(cases(&w, input), 0, "reopening must not refill a scale");
    let order = w
        .maybe_enqueue_replenishment(site, role, S::Flour)
        .expect("supply order");
    let meta = w.economy.production.freight_meta[&order.id];
    assert!(meta.from_regional_gateway && order.qty > 3 && order.qty <= target);
    w.economy
        .spoilage
        .record_produced(site, input, target - 3, false);
    let account = AccountId::Business(site);
    let cash = w.economy.accounts.balance(account);
    let mut json = w
        .restore_matching_json(&w.to_json().expect("save"))
        .expect("load");
    let mut binary = w
        .restore_matching_binary(&w.to_binary().expect("save"))
        .expect("load");
    for live in [&mut w, &mut json, &mut binary] {
        live.step_economy_ticks(500);
        assert_eq!(cases(live, input), target);
        assert_eq!(
            cash - live.economy.accounts.balance(account),
            meta.wholesale_cents * 3 / i64::from(order.qty)
        );
        assert_eq!(cases(live, output), max);
        assert!(live.economy.spoilage.check_item_conservation().is_ok());
        inspect_bins(live, &fx, role);
    }
    eprintln!(
        "Bakery {bins:?} complete at {target} raw and {max} finished, accepted 3 of {}",
        order.qty
    );
}

#[test]
fn each_trade_can_fill_its_installed_space_and_empty_one_product_without_repacking() {
    use FacilityRole::*;
    let mut displayed = 0;
    for (seed, role, floor) in [
        (42, Bakery, 0),
        (573114, Factory, 1),
        (99173, TextileApparelWorks, 0),
        (42, Mill, 1),
        (573114, SoapPaperWorks, 0),
        (99173, Dairy, 1),
    ] {
        let (mut w, fx, _) = arrive(seed, role, floor);
        let site = fx.door;
        let bins = w.economy.production.factories[&site]
            .workshop
            .expect("bins");
        let line = role.production_line().unwrap();
        let items: Vec<_> = line
            .inputs
            .iter()
            .map(|s| s.to_item_kind())
            .chain(line.outputs().map(|(item, _)| item))
            .collect();
        for &item in &items {
            let n = bins.limit(line, item);
            let have = w.economy.spoilage.site_qty(site, item);
            assert!(n > 0 && have <= n);
            w.economy
                .spoilage
                .record_produced(site, item, n - have, false);
        }
        inspect_bins(&w, &fx, role);
        let layout = |w: &Sandbox| {
            w.town_stock(&fx)
                .shelves
                .iter()
                .flat_map(|s| {
                    s.facings()
                        .map(move |(slot, item)| ((s.at.level, s.at.point, slot), item))
                })
                .collect::<BTreeMap<_, _>>()
        };
        let full = layout(&w);
        assert_eq!(
            full.len(),
            usize::from(bins.intake + bins.packing) * 18 + usize::from(bins.racks) * 72
        );
        displayed += full.len();
        for item in items {
            let n = bins.limit(line, item);
            let ledger = &mut w.economy.spoilage;
            ledger.record_produced(site, item, 1, false);
            let stock = w.town_stock(&fx);
            assert_eq!(layout(&w), full);
            assert_eq!(stock.reserve.len(), 1);
            assert_eq!(
                (stock.reserve[0].item, stock.reserve[0].quantity),
                (item, 1)
            );
            ledger_matches_displays(&w, &fx);
            assert_eq!(
                w.economy.spoilage.consume_from_site(site, item, u16::MAX),
                n + 1
            );
            inspect_bins(&w, &fx, role);
            let rest = layout(&w);
            assert_eq!(rest.len() + usize::from(n), full.len());
            for (at, &held) in &full {
                assert_eq!(rest.get(at).copied(), (held != item).then_some(held));
            }
            w.economy.spoilage.record_produced(site, item, n, false);
            assert_eq!(layout(&w), full);
        }
        assert!(w.economy.spoilage.check_item_conservation().is_ok());
    }
    eprintln!("six trades, {displayed} fixed slots");
}

#[test]
fn two_cooks_cannot_promise_the_same_input_or_the_same_space_on_a_packing_table() {
    use crate::agents::{AgentKinematic, AgentWarm};
    use worldgen::regional::town_interior::BenchUse;
    let role = FacilityRole::Bakery;
    let (mut w, fx, first) = arrive(42, role, 0);
    let site = fx.door;
    let flour = ItemKind::CornGrain;
    let bread = ItemKind::Bread;
    let staff = w.active_protagonist_id();
    let other = w
        .agents
        .spawn(
            AgentKinematic {
                pos_x: fx.entry.x,
                pos_y: fx.entry.y,
                ..Default::default()
            },
            AgentWarm {
                stable_id: 87_311,
                age_years: 30,
                ..Default::default()
            },
        )
        .expect("colleague");
    let floor = fx.floor(0).unwrap();
    let to = floor
        .fixtures
        .iter()
        .find(|f| {
            f.point != first.at.point && floor.bench_use(f.point) == Some(BenchUse::Processing)
        })
        .expect("second bakery machine")
        .point;
    w.set_active_protagonist(other).unwrap();
    walk(&mut w, to);
    let second = w.player_usable_fixture_at(to).unwrap();
    assert_eq!(second.at.point, to);
    assert_eq!(second.kind, Action::Workstation);
    let have = w.economy.spoilage.site_qty(site, flour);
    w.economy.spoilage.consume_from_site(site, flour, have - 1);
    assert!(w.shift_wage_offer(second).is_some());
    assert!(w.start_fixture_action(staff, first).accepted);
    let cash = w.economy.accounts.balance(AccountId::Business(site));
    let json = w.to_json().unwrap();
    let saved = w.to_binary().unwrap();
    let live = w.restore_matching_json(&json).unwrap();
    let binary = w.restore_matching_binary(&saved).unwrap();
    for mut sim in [w, live, binary] {
        let cases = |w: &Sandbox, item| w.economy.spoilage.site_qty(site, item);
        let denied = |w: &mut Sandbox| {
            assert!(w.shift_wage_offer(second).is_none());
            assert!(!w.start_fixture_action(other, second).accepted);
            assert_eq!(w.economy.accounts.balance(AccountId::Business(site)), cash);
            assert!(w.agent_work_session(staff).is_some());
            assert!(w.agent_work_session(other).is_none());
        };
        denied(&mut sim);
        // A bakery earns 7 units per hour. Two overlapping bookings
        // therefore need three complete lots and leave 2 units of work.
        sim.economy.spoilage.record_produced(site, flour, 1, false);
        denied(&mut sim);
        sim.economy.spoilage.record_produced(site, flour, 1, false);
        let max = sim.economy.production.factories[&site]
            .workshop
            .unwrap()
            .limit(role.production_line().unwrap(), bread);
        sim.economy
            .spoilage
            .record_produced(site, bread, max - 11, false);
        denied(&mut sim);
        sim.economy.spoilage.consume_from_site(site, bread, 1);
        assert!(sim.start_player_fixture_action(second).accepted);
        sim.advance_time(WORLD_TICK * 59);
        assert_eq!(cases(&sim, flour), 3);
        assert_eq!(cases(&sim, bread), max - 12);
        sim.advance_time(WORLD_TICK);
        assert_eq!(cases(&sim, flour), 0);
        assert_eq!(cases(&sim, bread), max);
        assert_eq!(cases(&sim, ItemKind::PastryBox), 6);
        let f = &sim.economy.production.factories[&site];
        assert_eq!((f.total_produced, f.progress_milli_units), (12, 2_000));
        assert_eq!(sim.economy.production.total_wages_paid_cents, 3_000);
        assert!(sim.economy.spoilage.check_item_conservation().is_ok());
    }
}
