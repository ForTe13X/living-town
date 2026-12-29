mod shifts;
use super::*;
use crate::{PlayerFixtureActionKind as Action, agents::AgentId, economy::accounts::AccountId};
use std::{collections::BTreeMap, sync::Arc};
use worldgen::storeys::StoreyPosition;

fn walk(w: &mut Sandbox, goal: Point) -> usize {
    let path = w
        .local_actor_path(w.active_protagonist_id(), goal)
        .expect("same-storey route");
    for &to in &path {
        let p = w.player();
        assert!(w.step(to.x - p.x, to.y - p.y), "{p:?} -> {to:?}");
    }
    assert_eq!(w.player(), goal);
    path.len()
}

fn enter(
    w: &mut Sandbox,
    accepts: impl Fn(&Sandbox, &NonGridInteriorFixtures) -> bool,
) -> Arc<NonGridInteriorFixtures> {
    enter_matching(w, |_| true, accepts)
}

fn enter_matching(
    w: &mut Sandbox,
    candidate: impl Fn(Role) -> bool,
    accepts: impl Fn(&Sandbox, &NonGridInteriorFixtures) -> bool,
) -> Arc<NonGridInteriorFixtures> {
    let source = w.shared_worldgen();
    let WorldSource::Region(region) = source.as_ref() else {
        unreachable!()
    };
    for town in region.non_grid_towns() {
        for b in town.buildings.iter().filter(|b| candidate(b.role())) {
            let Some(fx) = region.shared_town_interior(b.id) else {
                continue;
            };
            if !accepts(w, &fx) || !w.move_near_outdoor(fx.approach, 0) {
                continue;
            }
            for next in [fx.door, fx.entry] {
                let p = w.player();
                assert!(w.step(next.x - p.x, next.y - p.y));
            }
            return fx;
        }
    }
    panic!("no reachable establishment")
}

fn actor_in_town(seed: u64) -> Sandbox {
    let mut w = Sandbox::new_region_version(seed, 400).expect("v400 region");
    w.ensure_player_agent();
    w.economy.ensure_player_account(50_000);
    w
}

fn ledger_matches_displays(w: &Sandbox, fx: &NonGridInteriorFixtures) {
    let stock = w.town_stock(fx);
    let mut accounted = BTreeMap::new();
    for line in stock
        .shelves
        .iter()
        .flat_map(|s| &s.goods)
        .chain(&stock.reserve)
    {
        assert_eq!(
            line.unit_price_cents,
            w.economy.prices.price_cents(fx.door, line.item)
        );
        *accounted.entry(line.item).or_insert(0u32) += u32::from(line.quantity);
    }
    for (&item, &qty) in w.economy.spoilage.site_stocks[&fx.door].iter() {
        assert_eq!(accounted.remove(&item).unwrap_or_default(), u32::from(qty));
    }
    assert!(accounted.is_empty());
}

#[test]
fn browsing_and_checkout_bind_a_specific_item_and_settle_once_across_both_saves() {
    for seed in [42, 573114, 99173] {
        let mut w = actor_in_town(seed);
        let fx = enter(&mut w, |w, fx| {
            fx.role == Role::GroceryShop
                && w.town_tenant(fx) == Some(FacilityRole::Grocery)
                && fx.retail_shelves.len() <= 12
        });
        let site = fx.door;
        ledger_matches_displays(&w, &fx);
        let stock = w.town_stock(&fx);
        let rack = stock
            .shelves
            .iter()
            .find(|s| s.public && s.goods.len() > 1)
            .expect("a public shelf with two item lines");
        let steps = walk(&mut w, rack.at.point);
        let old = w
            .player_usable_fixture_at(w.player())
            .expect("first shelf offer");
        assert_eq!(
            (old.at, old.kind, old.label),
            (rack.at, Action::ShopShelf, rack.goods[0].item.label())
        );
        let line = rack.goods[1];
        let second = w.cycle_player_shelf().expect("next item on the shelf");
        assert_eq!(
            (second.label, second.cost_cents),
            (line.item.label(), line.unit_price_cents)
        );
        assert_eq!(w.player_usable_fixture_at(w.player()), Some(second));
        assert_eq!(w.town_stock(&fx), stock);

        let till = AccountId::Business(site);
        let register = w.economy.accounts.balance(till);
        let buyer = w.economy.accounts.balance(AccountId::Player);
        assert!(!w.start_player_fixture_action(old).accepted);
        w.economy
            .prices
            .multipliers_bps
            .insert((site, line.item), 15_000);
        assert!(!w.start_player_fixture_action(second).accepted);
        let offer = w
            .player_usable_fixture_at(w.player())
            .expect("revised shelf price");
        assert_eq!(offer.label, line.item.label());
        assert!(offer.cost_cents > second.cost_cents);
        w.economy
            .venue_demand
            .venues
            .get_mut(&site)
            .expect("close the active shop")
            .manual_closed = true;
        assert!(!w.start_player_fixture_action(offer).accepted);
        w.economy
            .venue_demand
            .venues
            .get_mut(&site)
            .expect("reopen the shop")
            .manual_closed = false;
        assert_eq!(w.economy.accounts.balance(till), register);
        assert_eq!(w.economy.accounts.balance(AccountId::Player), buyer);

        let mut expected = w.economy.spoilage.site_stocks[&site].clone();
        *expected.get_mut(&line.item).expect("displayed quantity") -= 1;
        let purchase = w.start_player_fixture_action(offer);
        assert!(purchase.accepted, "{}", purchase.summary);
        assert_eq!(purchase.cost_cents, offer.cost_cents);
        assert_eq!(w.player_active_fixture_action(), Some(Action::ShopShelf));
        let json = w
            .restore_matching_json(&w.to_json().expect("save purchase as JSON"))
            .expect("resume JSON checkout");
        let packed = w
            .restore_matching_binary(&w.to_binary().expect("save purchase as binary"))
            .expect("resume binary checkout");
        for mut loaded in [w, json, packed] {
            assert_eq!(
                loaded.player_active_fixture_action(),
                Some(Action::ShopShelf)
            );
            for _ in 0..16 {
                loaded.step_agent_routine_tick(AgentId(0));
            }
            assert_eq!(loaded.player_active_fixture_action(), None);
            assert_eq!(
                loaded.economy.accounts.balance(till),
                register + offer.cost_cents
            );
            assert_eq!(
                loaded.economy.accounts.balance(AccountId::Player),
                buyer - offer.cost_cents
            );
            assert_eq!(loaded.economy.spoilage.site_stocks[&site], expected);
            assert!(
                loaded
                    .agents
                    .bag_of(AgentId(0))
                    .iter()
                    .any(|s| s.item == line.item && s.quantity == 1)
            );
            assert!(loaded.economy.spoilage.check_item_conservation().is_ok());
            ledger_matches_displays(&loaded, &fx);
        }
        eprintln!(
            "seed {seed} {steps} steps to {} at {} cents",
            offer.label, offer.cost_cents
        );
    }
}

#[test]
fn legacy_seats_keep_live_claims_and_unsighted_places_are_free_even_without_power() {
    use crate::agents::atomic_code;
    use worldgen::NonGridFixtureKind;

    let resting = |fx: &NonGridInteriorFixtures| {
        let floor = fx.floor(0)?;
        floor
            .fixtures
            .iter()
            .find(|f| f.kind == NonGridFixtureKind::StageSeat && floor.screen_at(f.point).is_none())
            .map(|f| f.point)
    };
    let mut w = actor_in_town(42);
    let fx = enter_matching(
        &mut w,
        |role| role == Role::CinemaEntertainment,
        |_, fx| {
            resting(fx).is_some()
                && fx
                    .floor(0)
                    .and_then(|f| f.auditorium.as_ref())
                    .is_some_and(|s| !s.views.is_empty())
        },
    );
    let rest = resting(&fx).expect("seat without screen");
    let guest = w.active_protagonist_id();
    walk(&mut w, rest);
    w.set_district_power(None, false);
    let cash = w.player_cents();
    let offer = w.player_usable_fixture_at(rest).expect("rest prompt");
    assert_eq!(
        (offer.at.point, offer.label, offer.cost_cents),
        (rest, "Take a break", 0)
    );
    let result = w.start_player_fixture_action(offer);
    assert!(result.accepted, "{result:?}");
    assert_eq!(w.agents.current_atomic_of(guest), atomic_code::SIT_QUIETLY);
    assert_eq!(w.player_cents(), cash);
    assert!(!w.has_venue_ticket(guest, fx.door));

    w.set_district_power(None, true);
    let show = fx
        .floor(0)
        .and_then(|f| f.auditorium.as_ref())
        .expect("concert hall");
    let place = show.views[0].seat;
    walk(&mut w, place);
    let offer = w.player_usable_fixture_at(place).expect("show prompt");
    assert!(w.start_player_fixture_action(offer).accepted);
    let chair = w
        .agent_routine(guest)
        .and_then(|s| s.claimed_affordance)
        .expect("claimed chair");
    let mut prior: serde_json::Value =
        serde_json::from_str(&w.to_json().expect("save")).expect("json");
    let living = prior["living_world"].as_object_mut().expect("living world");
    living
        .remove("department_revision")
        .expect("current service revision");
    living.insert("department_bindings".into(), true.into());
    let record = living["affordances"]
        .as_array_mut()
        .expect("services")
        .iter_mut()
        .find(|r| r["id"] == chair)
        .expect("saved live claim");
    record["requires_power"] = false.into();
    record["max_users"] = 4.into();

    let mut loaded = w
        .restore_matching_json(&prior.to_string())
        .expect("upgrade service rules");
    assert_eq!(loaded.player(), place);
    let held = loaded.ai_affordances().get(chair).expect("same service");
    assert_eq!((held.requires_power, held.max_users), (true, 1));
    assert_eq!(held.claimed_by, [guest]);
    assert!(loaded.has_venue_ticket(guest, fx.door));
    assert_eq!(loaded.player_cents(), w.player_cents());
    loaded.set_district_power(None, false);
    loaded.step_agent_routine_tick(guest);
    assert!(loaded.player_active_fixture_action().is_none());
}

#[test]
fn stockrooms_share_the_ledger_but_have_no_public_checkout() {
    let mut w = actor_in_town(42);
    let fx = enter(&mut w, |_, fx| {
        fx.role == Role::WarehouseDepot && fx.storey_count > 1
    });
    let stock = w.town_stock(&fx);
    assert!(stock.shelves.iter().any(|s| !s.goods.is_empty()));
    assert!(stock.shelves.iter().all(|s| !s.public));
    ledger_matches_displays(&w, &fx);
    for level in [0, 1] {
        if level > 0 {
            walk(&mut w, fx.stair_tile);
            assert!(w.use_stairs(true));
        }
        let rack = stock
            .shelves
            .iter()
            .find(|s| s.at.level == level)
            .expect("rack");
        walk(&mut w, rack.at.point);
        let prompt = w
            .player_usable_fixture_at(w.player())
            .expect("stockroom service");
        assert_eq!(
            prompt.at,
            StoreyPosition {
                point: w.player(),
                level
            }
        );
        assert_eq!(prompt.kind, Action::Workstation);
        let mut forged = prompt;
        forged.kind = Action::ShopShelf;
        assert!(!w.start_player_fixture_action(forged).accepted);
        assert_eq!(w.town_stock(&fx), stock);
    }
}

use crate::stock::ItemKind;

fn take_seat(w: &mut Sandbox, role: Role, action: Action) -> Point {
    let fx = enter(w, |w, fx| {
        fx.role == role
            && (role != Role::DinerCafe || w.town_tenant(fx) == Some(FacilityRole::Diner))
    });
    let service = fx
        .floor(0)
        .expect("ground floor")
        .fixtures
        .iter()
        .filter(|f| {
            role != Role::CinemaEntertainment
                || fx
                    .floor(0)
                    .and_then(|floor| floor.screen_at(f.point))
                    .is_some()
        })
        .map(|f| StoreyPosition {
            point: f.point,
            level: 0,
        })
        .find(|&at| {
            w.player_usable_fixture_at(at.point)
                .is_some_and(|p| p.at == at && p.kind == action)
        })
        .expect("ground floor service");
    walk(w, service.point);
    let prompt = w
        .player_usable_fixture_at(w.player())
        .expect("action at the selected service");
    assert_eq!((prompt.at, prompt.kind), (service, action));
    fx.door
}

fn check_bill(w: &mut Sandbox, site: Point, item: ItemKind, units: u16) {
    let till = AccountId::Business(site);
    let before = w.economy.accounts.balance(till);
    let cash = w.economy.accounts.balance(AccountId::Player);
    let qty = w.economy.spoilage.site_qty(site, item);
    let first = w
        .player_usable_fixture_at(w.player())
        .expect("quoted service");
    assert!(first.cost_cents > 0, "{first:?}");
    w.economy
        .prices
        .multipliers_bps
        .insert((site, item), 15_000);
    let offer = w
        .player_usable_fixture_at(w.player())
        .expect("revised service price");
    assert_eq!(offer.cost_cents, first.cost_cents * 3 / 2);
    w.drain_interaction_fx().for_each(drop);
    assert!(!w.start_player_fixture_action(first).accepted);
    let sale = w.start_player_fixture_action(offer);
    assert!(sale.accepted, "{}", sale.summary);
    assert_eq!(sale.cost_cents, offer.cost_cents);
    assert_eq!(before + sale.cost_cents, w.economy.accounts.balance(till));
    assert_eq!(
        cash - sale.cost_cents,
        w.economy.accounts.balance(AccountId::Player)
    );
    assert_eq!(w.economy.spoilage.site_qty(site, item) + units, qty);
    let events: Vec<_> = w
        .drain_interaction_fx()
        .filter(|e| e.cents_delta != 0)
        .collect();
    assert_eq!(events.len(), 1);
    assert_eq!(i64::from(events[0].cents_delta), -sale.cost_cents);
    assert_eq!(events[0].pos, offer.at);
    assert!(w.economy.spoilage.check_item_conservation().is_ok());
}

#[test]
fn dining_admission_and_clinic_share_the_quote_and_single_payment() {
    use crate::economy::TICKS_PER_DAY;
    for seed in [42, 573114, 99173] {
        let mut w = actor_in_town(seed);
        let diner = take_seat(&mut w, Role::DinerCafe, Action::DinerSeat);
        check_bill(&mut w, diner, ItemKind::PreparedBreakfast, 2);
        let cinema = take_seat(&mut w, Role::CinemaEntertainment, Action::EntertainmentSeat);
        check_bill(&mut w, cinema, ItemKind::AdmissionTicket, 1);
        let clinic = take_seat(&mut w, Role::ClinicApothecary, Action::ClinicTreatment);
        let mut needs = w.agents.needs_of(AgentId(0));
        needs.health = 38;
        w.agents.set_needs(AgentId(0), needs);
        let unattended = w
            .player_usable_fixture_at(w.player())
            .expect("unattended treatment offer");
        assert!(!w.start_player_fixture_action(unattended).accepted);
        assert_eq!(w.agents.needs_of(AgentId(0)).health, 38);
        let day = (w.inhabitant_tick() / TICKS_PER_DAY) as u32;
        w.economy
            .venue_demand
            .record_staff_shift(clinic, FacilityRole::Clinic, day, 25);
        check_bill(&mut w, clinic, ItemKind::Bandage, 1);
        assert!(w.agents.needs_of(AgentId(0)).health > 38);
    }
}

#[test]
fn a_ticket_follows_the_guest_through_seats_and_storeys_until_local_midnight() {
    use crate::{agents::atomic_code, routines::atomic::AtomicKind};
    let saleable = |fx: &NonGridInteriorFixtures, level| {
        fx.floor(level)
            .and_then(|floor| floor.auditorium.as_ref())
            .map_or(0, |show| show.views.len())
    };
    for seed in [42, 573114, 99173] {
        let mut w = actor_in_town(seed);
        let fx = enter(&mut w, |_, fx| {
            fx.role == Role::CinemaEntertainment && saleable(fx, 0) >= 2 && saleable(fx, 1) > 0
        });
        let seats = |level| {
            fx.floor(level)
                .expect("auditorium")
                .auditorium
                .as_deref()
                .expect("performance")
                .views
                .iter()
                .map(|f| f.seat)
                .collect::<Vec<_>>()
        };
        let front = seats(0);
        let site = fx.door;
        walk(&mut w, front[0]);
        let guest = w.active_protagonist_id();
        let summary = |w: &Sandbox| {
            (
                w.player_cents(),
                w.economy.accounts.balance(AccountId::Business(site)),
                w.economy.spoilage.site_qty(site, ItemKind::AdmissionTicket),
                w.agent_routine(guest).map_or(0, |s| s.entertainment_visits),
            )
        };
        let before = summary(&w);
        w.set_clock_minute_of_day(1439);
        let first = w.player_usable_fixture_at(w.player()).expect("seat");
        assert!(first.cost_cents > 0);
        w.set_district_power(None, false);
        assert!(!w.start_player_fixture_action(first).accepted);
        assert_eq!(summary(&w), before);
        w.set_district_power(None, true);
        w.drain_interaction_fx().for_each(drop);
        let result = w.start_player_fixture_action(first);
        assert!(result.accepted, "{result:?}");
        let paid = summary(&w);
        assert_eq!(
            paid,
            (
                before.0 - first.cost_cents,
                before.1 + first.cost_cents,
                before.2 - 1,
                1
            )
        );
        assert_eq!(w.agents.current_atomic_of(guest), atomic_code::WATCH_SHOW);
        let state = w.agent_routine(guest).expect("show");
        assert_eq!(
            state.active_atomic.as_ref().expect("watching").kind,
            AtomicKind::WatchShow
        );
        let chair = state.claimed_affordance.expect("held seat");
        assert!(w.has_venue_ticket(guest, site));
        assert!(!w.has_venue_ticket(AgentId(11), site));
        assert!(!w.has_venue_ticket(guest, fx.approach));
        let events = w.drain_interaction_fx().collect::<Vec<_>>();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].item, Some(ItemKind::AdmissionTicket));
        assert!(!w.step(2, 0));
        assert!(
            !w.start_player_fixture_action(first).accepted,
            "stale ticket price"
        );
        assert!(w.player_active_fixture_action().is_some());
        assert_eq!(summary(&w), paid);
        let json = w.to_json().expect("JSON");
        let bin = w.to_binary().expect("binary");
        for mut world in [
            w.restore_matching_json(&json).expect("load JSON"),
            w.restore_matching_binary(&bin).expect("load binary"),
        ] {
            assert!(world.has_venue_ticket(guest, site));
            walk(&mut world, front[1]);
            assert!(world.player_active_fixture_action().is_none());
            assert!(
                world
                    .ai_affordances()
                    .get(chair)
                    .expect("seat")
                    .is_available_at(world.inhabitant_tick(), None)
            );
            let change = |world: &mut Sandbox| {
                let offer = world
                    .player_usable_fixture_at(world.player())
                    .expect("second seat");
                assert_eq!(offer.cost_cents, 0);
                let needs = world.agents.needs_of(guest);
                let result = world.start_player_fixture_action(offer);
                assert!(result.accepted, "{result:?}");
                assert_eq!(world.agents.needs_of(guest), needs);
                assert_eq!(summary(world), paid);
                assert_eq!(
                    world.agents.current_atomic_of(guest),
                    atomic_code::WATCH_SHOW
                );
            };
            change(&mut world);
            walk(&mut world, fx.stair_tile);
            assert!(world.use_stairs(true));
            walk(&mut world, seats(1)[0]);
            change(&mut world);
            world.set_district_power(None, false);
            world.step_agent_routine_tick(guest);
            assert!(world.player_active_fixture_action().is_none());
            assert!(world.has_venue_ticket(guest, site));
            world.set_district_power(None, true);
            change(&mut world);
            assert_eq!(world.world_clock().minute_of_day, 1439);
            world.advance_time(crate::WORLD_TICK);
            assert_eq!(world.world_clock().minute_of_day, 0);
            assert!(!world.has_venue_ticket(guest, site));
            let next = world
                .player_usable_fixture_at(world.player())
                .expect("new day");
            assert!(next.cost_cents > 0);
            assert_eq!(summary(&world), paid);
        }
        eprintln!(
            "seed {seed}, three seat claims across two floors, one ticket, {} cents",
            first.cost_cents
        );
    }
}
