use super::*;
use crate::economy::accounts::AccountId;
use std::sync::Arc;
use worldgen::{NonGridBuildingRole as Role, regional::NonGridInteriorFixtures};

#[track_caller]
fn routine(w: &Sandbox, id: AgentId) -> &crate::routines::AgentRoutineState {
    w.agent_routine(id)
        .unwrap_or_else(|| panic!("missing routine for {id:?}"))
}

fn customer(
    seed: u64,
    role: Role,
    tenant: FacilityRole,
) -> (Sandbox, AgentId, Arc<NonGridInteriorFixtures>) {
    let mut w = Sandbox::new_region_version(seed, 400).expect("town");
    let handle = w.shared_worldgen();
    let WorldSource::Region(r) = handle.as_ref() else {
        unreachable!()
    };
    let site = r
        .non_grid_towns()
        .iter()
        .flat_map(|t| &t.buildings)
        .filter(|b| b.role() == role)
        .filter_map(|b| r.shared_town_interior(b.id))
        .find(|fx| {
            w.town_tenant(fx) == Some(tenant)
                && w.move_near_outdoor(fx.approach, 0)
                && w.can_step_between(fx.approach, fx.door)
        })
        .expect("operable venue");
    w.populate_regional_living_world(24);
    w.open_town_business(&site);
    w.index_town_fixtures(&site);
    let id = w.households.households[0].members[0].agent;
    let sid = w.economy_agent_id(id);
    w.economy
        .accounts
        .transfer(AccountId::Player, AccountId::for_agent(sid), 10_000)
        .expect("fund customer account");
    // Start on the street. Every step into the business is ordinary movement.
    let k = w.agents.get_kinematic_mut(id).expect("resident position");
    k.pos_x = site.approach.x;
    k.pos_y = site.approach.y;
    k.level = 0;
    (w, id, site)
}

fn arrive(w: &mut Sandbox, id: AgentId, goal: AiGoal, site: Point, action: AtomicKind) -> Visit {
    let s = w.routines.agents.entry(id).or_default();
    s.active_goal = Some(goal);
    s.active_venue_target = Some(site);
    let at = w.venue_stop(id, site, goal).expect("working side");
    assert!(w.start_agent_atomic(id, action).is_err(), "remote visit");
    for _ in 0..120 {
        if w.agent_position(id) == at {
            break;
        }
        let before = w.agent_position(id);
        assert!(w.step_toward_fixture(id, at), "{before:?} -> {at:?}");
    }
    assert_eq!(w.agent_position(id), at);
    w.start_agent_atomic(id, action)
        .expect("begin the reserved visit");
    let visit = routine(w, id).active_visit.expect("reserved visit");
    assert_eq!((visit.site, visit.at), (site, at));
    visit
}

fn finish(w: &mut Sandbox, id: AgentId) -> Vec<SkuInteractionEvent> {
    for _ in 0..16 {
        w.advance_inhabitants();
        w.step_agent_routine_tick(id);
        if routine(w, id).active_atomic.is_none() {
            break;
        }
    }
    assert!(routine(w, id).active_atomic.is_none());
    assert!(routine(w, id).active_visit.is_none());
    w.drain_interaction_fx()
        .filter(|e| e.actor == id && e.cents_delta < 0)
        .collect()
}

#[test]
fn a_resident_buys_only_the_bound_line_once_and_aborts_a_displaced_or_sold_out_order() {
    for seed in [42, 573114, 99173] {
        let (mut w, id, fx) = customer(seed, Role::GroceryShop, FacilityRole::Grocery);
        let visit = arrive(
            &mut w,
            id,
            AiGoal::ShopGroceries,
            fx.door,
            AtomicKind::LeisureActivity(LeisureActivity::Shopping),
        );
        let item = visit.item.expect("exact item");
        let units = w.displayed_units(visit, item);
        let till = AccountId::Business(fx.door);
        let before = w.economy.accounts.balance(till);
        let qty = w.economy.spoilage.site_qty(fx.door, item);
        let _ = w.drain_interaction_fx().count();
        let json = w.to_json().expect("save JSON");
        let packed = w.to_binary().expect("save binary");
        let mut moved = w.restore_matching_json(&json).expect("resume JSON");
        moved
            .agents
            .get_kinematic_mut(id)
            .expect("resident position")
            .level = visit.at.level + 1;
        assert!(finish(&mut moved, id).is_empty());
        assert_eq!(moved.economy.accounts.balance(till), before);
        let mut sold_out = w.restore_matching_binary(&packed).expect("resume binary");
        sold_out
            .economy
            .spoilage
            .consume_from_site(fx.door, item, qty);
        assert!(finish(&mut sold_out, id).is_empty());
        assert_eq!(sold_out.economy.accounts.balance(till), before);
        let a = w.restore_matching_json(&json).expect("resume JSON");
        let b = w.restore_matching_binary(&packed).expect("resume binary");
        for mut test in [w, a, b] {
            assert_eq!(routine(&test, id).active_visit, Some(visit));
            let receipts = finish(&mut test, id);
            assert_eq!(receipts.len(), 1, "{seed} {visit:?}");
            assert_eq!(receipts[0].item, Some(item));
            let bought = qty - test.economy.spoilage.site_qty(fx.door, item);
            assert!((1..=units).contains(&bought));
            let paid = -i64::from(receipts[0].cents_delta);
            assert_eq!(
                paid,
                test.economy.prices.price_cents(fx.door, item) * i64::from(bought)
            );
            assert_eq!(test.economy.accounts.balance(till), before + paid);
        }
    }
}

#[test]
fn a_closed_kitchen_does_not_feed_the_waiting_customer() {
    for seed in [42, 573114, 99173] {
        let (mut w, id, fx) = customer(seed, Role::DinerCafe, FacilityRole::Diner);
        let mut needs = w.agents.needs_of(id);
        needs.hunger = 74;
        w.agents.set_needs(id, needs);
        let dinner = AtomicKind::LeisureActivity(LeisureActivity::Restaurants);
        arrive(&mut w, id, AiGoal::DineOut, fx.door, dinner);
        let stock = w.economy.spoilage.site_stocks[&fx.door].clone();
        let till = AccountId::Business(fx.door);
        let before = w.economy.accounts.balance(till);
        w.economy
            .venue_demand
            .venues
            .get_mut(&fx.door)
            .expect("close the diner")
            .manual_closed = true;
        assert!(finish(&mut w, id).is_empty());
        assert!(w.agents.needs_of(id).hunger >= 74);
        assert_eq!(w.economy.accounts.balance(till), before);
        assert_eq!(stock, w.economy.spoilage.site_stocks[&fx.door]);
        w.economy
            .venue_demand
            .venues
            .get_mut(&fx.door)
            .expect("reopen the diner")
            .manual_closed = false;
        w.start_agent_atomic(id, dinner).expect("start dinner");
        let receipts = finish(&mut w, id);
        assert_eq!(receipts.len(), 1);
        assert_eq!(w.agents.needs_of(id).hunger, 31);
        let item = receipts[0].item.expect("exact item");
        assert_eq!(w.economy.spoilage.site_qty(fx.door, item) + 2, stock[&item]);
    }
}

#[test]
fn a_meal_requires_one_real_portion_and_refunds_it_on_interruption() {
    let mut w = Sandbox::new(731);
    let id = w.ensure_player_agent();
    for item in ItemKind::meal_items() {
        w.remove_agent_bag_item(id, item, u16::MAX);
    }
    assert!(w.start_agent_atomic(id, AtomicKind::EatMeal).is_err());
    assert!(w.add_agent_bag_item(id, ItemKind::Apple, 1));
    let bag = |w: &Sandbox| -> u16 {
        w.agents
            .bag_of(id)
            .iter()
            .filter(|s| s.item == ItemKind::Apple)
            .map(|s| s.quantity)
            .sum()
    };
    w.start_agent_atomic(id, AtomicKind::EatMeal)
        .expect("reserve one portion");
    assert_eq!(bag(&w), 0);
    assert!(w.abort_agent_atomic(id, true));
    assert_eq!(bag(&w), 1);
    w.start_agent_atomic(id, AtomicKind::LunchBreak)
        .expect("reserve lunch");
    assert!(finish(&mut w, id).is_empty());
    assert_eq!(bag(&w), 0);
    assert!(w.start_agent_atomic(id, AtomicKind::LunchBreak).is_err());
}

#[test]
fn a_library_cannot_mark_attendance_or_clear_an_errand_at_a_closed_bank() {
    for (seed, tenant, goal, code) in [
        (
            42,
            FacilityRole::Library,
            AiGoal::VisitLibrary,
            atomic_code::VISIT_LIBRARY,
        ),
        (
            573114,
            FacilityRole::School,
            AiGoal::AttendSchool,
            atomic_code::ATTEND_SCHOOL,
        ),
        (
            99173,
            FacilityRole::CivicBankPost,
            AiGoal::CivicErrand,
            atomic_code::CIVIC_ERRAND,
        ),
    ] {
        let (mut w, id, fx) = customer(seed, Role::CivicHall, tenant);
        let mut circuit = w.ensure_circadian_circuit(id);
        circuit.civic_slot = Some(fx.door);
        circuit.library_slot = Some(fx.door);
        circuit.school_slot = Some(fx.door);
        let requested = if goal == AiGoal::VisitLibrary {
            AiGoal::AttendSchool
        } else {
            goal
        };
        let (actual, site, at) = w
            .civic_stop(id, &circuit, requested, |_| false)
            .expect("service");
        assert_eq!((actual, site), (goal, fx.door));
        let reading = AtomicKind::LeisureActivity(LeisureActivity::Reading);
        let state = w.routines.agents.get_mut(&id).expect("scheduled resident");
        state.active_goal = Some(goal);
        state.active_venue_target = Some(site);
        let request = |w: &mut Sandbox| w.start_agent_atomic_with_code(id, reading, Some(code));
        assert!(request(&mut w).is_err(), "outside");
        for _ in 0..120 {
            if w.agent_position(id) == at {
                break;
            }
            assert!(w.step_toward_fixture(id, at));
        }
        assert_eq!(w.agent_position(id), at);
        assert!(w.civic_stop(id, &circuit, requested, |_| true).is_none());
        let before = routine(&w, id).school_sessions_completed;
        for closed in [true, false] {
            request(&mut w).expect("at a valid desk");
            let visit = routine(&w, id).active_visit.expect("reserved visit");
            assert_eq!((visit.site, visit.at, visit.goal), (site, at, goal));
            w.economy
                .venue_demand
                .venues
                .get_mut(&site)
                .expect("registered civic service")
                .manual_closed = closed;
            for _ in 0..60 {
                w.advance_inhabitants();
                w.step_agent_routine_tick(id);
                if routine(&w, id).active_atomic.is_none() {
                    break;
                }
            }
            let st = routine(&w, id);
            assert!(st.active_atomic.is_none() && st.active_visit.is_none());
            assert_eq!(
                st.school_sessions_completed - before,
                u32::from(!closed && goal == AiGoal::AttendSchool)
            );
            if closed {
                assert!(request(&mut w).is_err());
                assert!(w.civic_stop(id, &circuit, requested, |_| false).is_none());
                w.economy
                    .venue_demand
                    .venues
                    .get_mut(&site)
                    .expect("reopen civic service")
                    .manual_closed = false;
            }
        }
    }
}

fn end_shift(w: &mut Sandbox, id: AgentId) -> Vec<SkuInteractionEvent> {
    for _ in 0..60 {
        w.advance_inhabitants();
        w.step_agent_routine_tick(id);
    }
    let state = routine(w, id);
    assert!(state.active_shift.is_none() && state.active_atomic.is_none());
    w.drain_interaction_fx()
        .filter(|e| e.actor == id && e.cents_delta > 0)
        .collect()
}

fn staffed_shop(seed: u64) -> (Sandbox, AgentId, Arc<NonGridInteriorFixtures>) {
    staffed_site(seed, Role::GroceryShop, FacilityRole::Grocery)
}

fn staffed_site(
    seed: u64,
    use_kind: Role,
    role: FacilityRole,
) -> (Sandbox, AgentId, Arc<NonGridInteriorFixtures>) {
    let (mut w, _, fx) = customer(seed, use_kind, role);
    w.set_clock_minute_of_day(9 * 60);
    let id = w
        .households
        .households
        .iter()
        .flat_map(|h| &h.members)
        .find(|m| m.bracket == AgeBracket::Adult && m.workplace != Some(fx.door))
        .expect("adult without a shift here")
        .agent;
    let k = w.agents.get_kinematic_mut(id).expect("resident position");
    k.pos_x = fx.approach.x;
    k.pos_y = fx.approach.y;
    k.level = 0;
    let old = routine(&w, id)
        .chain
        .as_ref()
        .expect("original routine chain")
        .workplace;
    w.ensure_circadian_circuit(id);
    assert!(w.households.assign_member_job(
        id,
        Some(fx.door),
        Some(role),
        role.hourly_wage_cents()
    ));
    w.sync_employment_routes();
    assert_ne!(old, Some(fx.door));
    assert!(!w.routines.circuits.contains_key(&id));
    let at = w
        .ensure_circadian_circuit(id)
        .work_slot
        .expect("staff post");
    let st = w.routines.agents.get_mut(&id).expect("scheduled resident");
    assert_eq!(
        st.chain.as_ref().expect("new routine chain").workplace,
        Some(fx.door)
    );
    st.active_goal = Some(employment::duty(role));
    st.active_venue_target = Some(fx.door);
    let work = AtomicKind::WorkShift;
    assert!(w.start_agent_atomic(id, work).is_err(), "remote shift");
    for _ in 0..120 {
        if w.agent_position(id) == at {
            break;
        }
        assert!(w.step_toward_fixture(id, at));
    }
    assert_eq!(w.agent_position(id), at);
    assert!(
        w.start_agent_atomic_with_code(id, work, Some(atomic_code::CLEAN_RESTROOM))
            .is_err()
    );
    w.start_agent_atomic(id, work)
        .expect("clock in at the assigned post");

    (w, id, fx)
}

#[test]
fn a_shift_stays_at_one_working_side_and_only_the_original_employer_can_pay() {
    for seed in [42, 573114, 99173] {
        let (w, id, _) = staffed_shop(seed);
        let at = w.agent_position(id);
        let shift = routine(&w, id).active_shift.expect("assigned shift");
        assert!(routine(&w, id).claimed_affordance.is_some());
        let payee = AccountId::for_agent(w.economy_agent_id(id));
        let balance = w.economy.accounts.balance(payee);
        let wages = w.economy.production.total_wages_paid_cents;
        let json = w.to_json().expect("save JSON");
        let bin = w.to_binary().expect("save binary");
        let mut moved = w.restore_matching_binary(&bin).expect("resume binary");
        moved
            .agents
            .get_kinematic_mut(id)
            .expect("resident position")
            .level += 1;
        assert!(end_shift(&mut moved, id).is_empty());
        assert_eq!(moved.economy.accounts.balance(payee), balance);
        let mut transferred = w.restore_matching_json(&json).expect("resume JSON");
        assert!(transferred.households.assign_member_job(id, None, None, 0));
        transferred.sync_employment_routes();
        let state = routine(&transferred, id);
        assert!(
            state.active_atomic.is_none()
                && state.active_shift.is_none()
                && state.claimed_affordance.is_none()
        );
        assert!(end_shift(&mut transferred, id).is_empty());
        assert_eq!(transferred.economy.production.total_wages_paid_cents, wages);
        let a = w.restore_matching_json(&json).expect("resume JSON");
        let b = w.restore_matching_binary(&bin).expect("resume binary");
        for mut live in [w, a, b] {
            assert_eq!(routine(&live, id).active_shift, Some(shift));
            let paid = end_shift(&mut live, id);
            assert_eq!(paid.len(), 1, "{seed} {at:?}");
            assert_eq!(paid[0].pos, at);
            let amount = i64::from(paid[0].cents_delta);
            assert_eq!(live.economy.accounts.balance(payee), balance + amount);
            assert_eq!(
                live.economy.production.total_wages_paid_cents,
                wages + amount
            );
        }
    }
}

#[test]
fn a_clerk_hands_over_the_shelf_order_only_while_on_duty() {
    use crate::dialogue::{DialogueAction, DialogueOffer};
    for seed in [42, 573114, 99173] {
        let (mut w, id, fx) = staffed_shop(seed);
        w.ensure_player_agent();
        let player = w.active_protagonist_id();
        w.economy.ensure_player_account(50_000);
        for next in [fx.door, fx.entry] {
            let p = w.player();
            assert!(w.step(next.x - p.x, next.y - p.y));
        }
        let staff = w.agent_position(id);
        let stock = w.town_stock(&fx);
        let attended = stock
            .shelf_at(staff)
            .is_some_and(|s| s.public && !s.goods.is_empty());
        let mut approaches = stock
            .shelves
            .iter()
            .filter(|s| s.public && s.at.level == 0 && !s.goods.is_empty())
            .flat_map(|s| {
                let point = s.at.point;
                std::iter::once(point).chain(
                    crate::nav::DIRS
                        .iter()
                        .map(move |&(dx, dy, _)| Point::new(point.x + dx, point.y + dy)),
                )
            })
            .filter(|&p| p != staff.point && fx.walkable(0, p))
            .collect::<Vec<_>>();
        approaches.sort_by_key(|p| {
            (
                p.x.abs_diff(staff.point.x) + p.y.abs_diff(staff.point.y),
                *p,
            )
        });
        approaches.dedup();
        let sale = approaches
            .into_iter()
            .find_map(|point| {
                let route = w.local_actor_path(player, point)?;
                if route.contains(&staff.point) {
                    return None;
                }
                for next in route {
                    let p = w.player();
                    assert!(w.step(next.x - p.x, next.y - p.y));
                }
                w.interaction_menu_for(id)?
                    .offers
                    .into_iter()
                    .find_map(|o| match o {
                        DialogueOffer::CounterOrder(line) => Some(line),
                        _ => None,
                    })
            })
            .unwrap_or_else(|| panic!("{seed} no public shelf in reach of {staff:?}"));
        assert_eq!(sale.site, fx.door);
        eprintln!(
            "clerk at {staff:?} sale at {:?} customer {:?}, staffed {attended}",
            sale.at,
            w.player()
        );
        let lease = routine(&w, id).claimed_affordance.expect("leased fixture");
        let buy = DialogueAction::Order(sale);
        let till = AccountId::Business(fx.door);
        let clerk = AccountId::for_agent(w.economy_agent_id(id));
        let balance = w.economy.accounts.balance(till);
        let personal = w.economy.accounts.balance(clerk);
        let before = w.player_cents();
        let q = w.economy.spoilage.site_qty(fx.door, sale.item);
        let mut stale = w
            .restore_matching_binary(&w.to_binary().expect("save binary"))
            .expect("resume binary");
        stale.abort_agent_atomic(id, true);
        assert!(!stale.execute_dialogue_action(id, buy).accepted);
        assert_eq!(stale.player_cents(), before);
        assert_eq!(stale.economy.spoilage.site_qty(fx.door, sale.item), q);
        let receipt = w.execute_dialogue_action(id, buy);
        assert!(receipt.accepted, "{}", receipt.summary);
        assert_eq!(receipt.cents_delta, -sale.price_cents);
        assert_eq!(w.player_cents(), before - sale.price_cents);
        assert_eq!(w.economy.spoilage.site_qty(fx.door, sale.item), q - 1);
        assert_eq!(w.economy.accounts.balance(till), balance + sale.price_cents);
        assert_eq!(w.economy.accounts.balance(clerk), personal);
        assert_eq!(routine(&w, id).claimed_affordance, Some(lease));
        let used = routine(&w, player)
            .claimed_affordance
            .expect("leased fixture");
        assert_eq!(used == lease, sale.at == staff);
        let binding = w
            .ai_affordances()
            .at_position(sale.at)
            .find(|a| a.id == used)
            .expect("sales claim");
        assert!(binding.claimed_by.contains(&player));
        assert_eq!(binding.claimed_by.contains(&id), sale.at == staff);
        assert!(binding.claimed_by.len() <= usize::from(binding.max_users));
    }
}

#[test]
fn a_cinema_charges_one_admission_per_evening_and_lost_seats_give_no_credit() {
    for seed in [42, 573114, 99173] {
        let (mut w, id, fx) =
            customer(seed, Role::CinemaEntertainment, FacilityRole::Entertainment);
        let goal = AiGoal::SeekEntertainment(EntertainmentVenue::Cinema);
        let action = AtomicKind::LeisureActivity(LeisureActivity::Reading);
        arrive(&mut w, id, goal, fx.door, action);
        let mut stale = w
            .restore_matching_json(&w.to_json().expect("save JSON"))
            .expect("resume JSON");
        stale
            .agents
            .get_kinematic_mut(id)
            .expect("resident position")
            .level += 1;
        let before = stale.agents.drives_of(id);
        assert!(finish(&mut stale, id).is_empty());
        assert!(stale.agents.drives_of(id).fun <= before.fun);
        let state = routine(&stale, id);
        assert!(state.last_admission_day.is_none());
        assert_eq!(state.entertainment_visits, 0);
        let fee = w.admission_price(fx.door, 600);
        let paid = finish(&mut w, id);
        assert_eq!(paid.len(), 1);
        assert_eq!(i64::from(paid[0].cents_delta), -fee);
        let mut reload = w
            .restore_matching_binary(&w.to_binary().expect("save binary"))
            .expect("resume binary");
        assert_eq!(routine(&reload, id).entertainment_visits, 1);
        assert!(routine(&reload, id).last_admission_day.is_some());
        assert!(reload.start_agent_atomic(id, action).is_err());
    }
}

#[test]
fn hired_machine_operators_work_the_whole_hour_and_must_retain_their_tools() {
    use FacilityRole::*;
    for (seed, role) in [
        (42, Bakery),
        (573114, Factory),
        (99173, TextileApparelWorks),
        (42, Mill),
        (573114, SoapPaperWorks),
        (99173, Dairy),
    ] {
        let (mut w, id, fx) = staffed_site(seed, Role::WorkshopIndustrial, role);
        let clock = |w: &Sandbox| w.agent_work_session(id).expect("live shift");
        let terms = clock(&w);
        let service = crate::town_business::TownService::at(&fx, terms.post).expect("machine");
        assert!(service.is_machine(), "{seed} {role:?} {service:?}");
        assert_eq!(terms.total_ticks, 60);
        assert_eq!(terms.site, fx.door);
        let payee = AccountId::for_agent(w.economy_agent_id(id));
        let cash = w.economy.accounts.balance(payee);
        let tick = |w: &mut Sandbox| {
            w.advance_inhabitants();
            w.step_agent_routine_tick(id);
        };
        for _ in 0..41 {
            tick(&mut w);
        }
        assert_eq!(clock(&w).remaining_ticks, 19);
        let save = w.to_binary().expect("save employed worker");
        for reason in ["power", "lease", "materials"] {
            let mut interrupted = w.restore_matching_binary(&save).expect("load");
            match reason {
                "power" => interrupted.set_district_power(Some(fx.door), false),
                "lease" => {
                    let key = routine(&interrupted, id).claimed_affordance.expect("claim");
                    interrupted.ai_affordances_mut().release_affordance(id, key);
                }
                _ => {
                    let input = role.production_line().expect("industrial producer").inputs[0]
                        .to_item_kind();
                    interrupted
                        .economy
                        .spoilage
                        .consume_from_site(fx.door, input, u16::MAX);
                }
            }
            tick(&mut interrupted);
            assert!(
                routine(&interrupted, id).active_shift.is_none(),
                "{role:?} {reason}"
            );
            for _ in 0..18 {
                tick(&mut interrupted);
            }
            assert_eq!(interrupted.economy.accounts.balance(payee), cash);
        }
        let mut w = w.restore_matching_binary(&save).expect("resume staff");
        for _ in 0..18 {
            tick(&mut w);
        }
        assert_eq!(clock(&w).remaining_ticks, 1);
        assert_eq!(w.economy.accounts.balance(payee), cash);
        tick(&mut w);
        assert!(w.agent_work_session(id).is_none());
        assert_eq!(w.economy.accounts.balance(payee), cash + terms.wage_cents);
        assert_eq!(
            w.economy.production.facility_work_hours.get(&fx.door),
            Some(&1.0)
        );
        w.step_economy_ticks(1);
        assert_eq!(w.economy.production.factories[&fx.door].total_produced, 4);
        eprintln!(
            "{seed} {role:?} rostered {id:?} at {:?}, {} cents",
            terms.post, terms.wage_cents
        );
    }
}

#[test]
fn a_shopper_can_reduce_the_order_but_cannot_combine_two_short_balances() {
    // Change the budget after selecting a shelf. The visit still quotes
    // the same item and has to settle against one payer at the till.
    let mut large_shelves = 0;
    for (seed, affordable) in [(42, true), (573114, false), (99173, true)] {
        let (mut w, id, fx) = customer(seed, Role::GroceryShop, FacilityRole::Grocery);
        let goal = AiGoal::ShopGroceries;
        let order = arrive(
            &mut w,
            id,
            goal,
            fx.door,
            AtomicKind::LeisureActivity(LeisureActivity::Shopping),
        );
        let item = order.item.expect("bound shelf item");
        let unit = w.economy.prices.price_cents(fx.door, item);
        assert!(unit > 1);
        if affordable && w.displayed_units(order, item) > 1 {
            large_shelves += 1;
        }
        let before = w.economy.spoilage.site_qty(fx.door, item);
        let personal = AccountId::for_agent(w.economy_agent_id(id));
        let family = AccountId::Household(w.household_of(id).expect("buyer").id);
        let till = AccountId::Business(fx.door);
        let cash = w.economy.accounts.balance(till);
        for (account, limit) in [
            (personal, unit - 1),
            (family, unit - i64::from(!affordable)),
        ] {
            let excess = w.economy.accounts.balance(account) - limit;
            w.economy
                .accounts
                .transfer(account, AccountId::Player, excess)
                .expect("other expenses");
        }
        let sum = w.economy.accounts.sum_all_balances();
        let _ = w.drain_interaction_fx().count();
        let bills = finish(&mut w, id);
        let quantity = u16::from(affordable);
        assert_eq!(bills.len(), usize::from(quantity));
        assert_eq!(
            before - w.economy.spoilage.site_qty(fx.door, item),
            quantity
        );
        assert_eq!(
            w.economy.accounts.balance(till) - cash,
            i64::from(quantity) * unit
        );
        assert_eq!(w.economy.accounts.balance(personal), unit - 1);
        assert_eq!(
            w.economy.accounts.balance(family),
            if affordable { 0 } else { unit - 1 }
        );
        assert_eq!(w.economy.accounts.sum_all_balances(), sum);
    }
    assert!(large_shelves > 0);
}
