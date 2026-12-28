use super::*;
use crate::{
    ActionResult, PlayerFixtureActionKind as Action, agents::AgentId,
    ai::affordances::AffordanceKind as Service, economy::accounts::AccountId,
};

fn sites(w: &Sandbox) -> Vec<(Point, ShopProgram)> {
    let WorldSource::Region(region) = w.worldgen() else {
        unreachable!()
    };
    let mut sites = Vec::new();
    let mut scanned = 0;
    region.visit_neighborhood_buildings(w.player(), w.pinned_legacy_building(), |_, b| {
        scanned += 1;
        if let Some(program) = w.shop_program(b)
            && program.checkout.is_some()
        {
            sites.push((b.door, program));
        }
        scanned < 1300 && sites.len() < 24
    });
    sites
}

fn step(w: &mut Sandbox, to: Point) {
    let p = w.player();
    let (dx, dy) = (to.x - p.x, to.y - p.y);
    if !w.can_step_between(p, to) {
        assert_eq!(
            w.operate_door_for(AgentId(0), to, false),
            ActionResult::DoorOpened
        );
    }
    assert!(w.step(dx, dy), "{p:?} -> {to:?}");
}

fn order_at(w: &mut Sandbox, desk: SalesDesk) -> crate::PlayerUsableFixture {
    for to in w
        .local_actor_path(AgentId(0), desk.customer)
        .expect("public route")
    {
        step(w, to);
    }
    assert_eq!(w.player(), desk.customer);
    assert!(crate::cardinal_neighbors(desk.customer, desk.fixture));
    w.player_usable_fixture_at(w.player())
        .expect("staffed counter")
}

fn visit(
    w: &mut Sandbox,
    candidates: &[(Point, ShopProgram)],
    accept: impl Fn(ShopProgram) -> bool,
) -> ShopProgram {
    for &(door, program) in candidates {
        if !accept(program) {
            continue;
        }
        for &(dx, dy, _) in &crate::nav::DIRS {
            let outside = Point::new(door.x + dx, door.y + dy);
            if !w.move_near_outdoor(outside, 0) {
                continue;
            }
            if !w.can_step_between(outside, door)
                && w.operate_door_for(AgentId(0), door, false) != ActionResult::DoorOpened
            {
                continue;
            }
            step(w, door);
            assert_eq!(
                w.economy.production.role_of(program.site),
                Some(program.role())
            );
            assert!(w.has_checkout(program.site));
            assert_ne!(
                w.player_usable_fixture_at(door).map(|p| p.kind),
                Some(Action::ShopShelf)
            );
            return program;
        }
    }
    panic!("no public entrance for the selected trade")
}

#[test]
fn shops_sell_their_own_goods_and_only_a_fitted_market_can_serve_meals() {
    for seed in [42, 573114, 731] {
        let mut w = Sandbox::new_region_version(seed, 300).unwrap();
        w.ensure_player_agent();
        w.economy.ensure_player_account(50_000);
        let candidates = sites(&w);
        for goods in [
            ShopGoods::Clothing,
            ShopGoods::Books,
            ShopGoods::Hardware,
            ShopGoods::Groceries,
        ] {
            let plan = visit(&mut w, &candidates, |p| {
                p.goods == goods && p.food.is_none()
            });
            let site = plan.site;
            assert!(!w.ai_affordances().has_kind(Service::CafeTable, Some(site)));
            assert!(!w.routines.venues.diners.contains(&site));
            let goods = w.counter_goods(site);
            assert!(!goods.is_empty());
            let before = w.economy.accounts.balance(AccountId::Business(site));
            let bins = w.active_stock();
            let prompt = order_at(&mut w, plan.checkout.unwrap());
            if plan.goods == ShopGoods::Clothing {
                assert_eq!(prompt.kind, Action::WardrobeChange);
            } else {
                assert_eq!(prompt.kind, Action::ShopShelf);
                assert_eq!(prompt.label, goods[0].item.label());
                assert_eq!(prompt.cost_cents, goods[0].unit_price_cents);
            }
            let sale = w.start_player_fixture_action(prompt);
            assert!(sale.accepted, "{plan:?}: {sale:?}");
            assert_eq!(sale.cost_cents, prompt.cost_cents);
            assert_eq!(
                w.economy.accounts.balance(AccountId::Business(site)),
                before + sale.cost_cents
            );
            assert_eq!(bins, w.active_stock());
            for _ in 0..32 {
                w.step_agent_routine_tick(AgentId(0));
            }
        }
    }
}

#[test]
fn groceries_and_meals_use_separate_positions_and_one_till_before_and_after_a_census() {
    for seed in [42, 573114, 731] {
        let mut w = Sandbox::new_region_version(seed, 300).unwrap();
        w.ensure_player_agent();
        w.economy.ensure_player_account(50_000);
        let candidates = sites(&w);
        let plan = visit(&mut w, &candidates, |p| p.food.is_some());
        let site = plan.site;
        let checkout = plan.checkout.unwrap();
        let kitchen = plan.food.unwrap();
        assert_ne!(kitchen.customer, checkout.customer);
        assert_ne!(kitchen.fixture, checkout.fixture);
        let old = order_at(&mut w, checkout);
        assert_eq!(old.kind, Action::ShopShelf);
        let selected = w.cycle_player_shelf().unwrap();
        let item = w.counter_goods(site)[1].item;
        assert_eq!(selected.label, item.label());
        assert!(!w.start_player_fixture_action(old).accepted);
        let bill = order_at(&mut w, kitchen);
        assert_eq!(bill.kind, Action::DinerSeat);
        assert_eq!(bill.cost_cents, w.meal_price(site, 2).unwrap());
        assert!(!w.start_player_fixture_action(selected).accepted);
        let till = AccountId::Business(site);
        let initial = w.economy.accounts.balance(till);
        let food = w.economy.spoilage.site_food_units(site);
        w.economy
            .venue_demand
            .venues
            .get_mut(&site)
            .unwrap()
            .manual_closed = true;
        assert!(!w.start_player_fixture_action(bill).accepted);
        w.economy
            .venue_demand
            .venues
            .get_mut(&site)
            .unwrap()
            .manual_closed = false;
        let out = w.start_player_fixture_action(bill);
        assert!(out.accepted, "{out:?}");
        assert_eq!(out.cost_cents, bill.cost_cents);
        assert_eq!(w.economy.spoilage.site_food_units(site), food - 2);
        let packed = w.restore_matching_binary(&w.to_binary().unwrap()).unwrap();
        let json = w.restore_matching_json(&w.to_json().unwrap()).unwrap();
        for mut loaded in [w, packed, json] {
            assert!(loaded.routines.venues.diners.contains(&site));
            assert_eq!(
                loaded.player_active_fixture_action(),
                Some(Action::DinerSeat)
            );
            for _ in 0..32 {
                loaded.step_agent_routine_tick(AgentId(0));
            }
            assert_eq!(
                loaded.economy.accounts.balance(till),
                initial + bill.cost_cents
            );
            let before = loaded.economy.spoilage.site_qty(site, item);
            order_at(&mut loaded, checkout);
            assert!(!loaded.start_player_fixture_action(bill).accepted);
            let quote = loaded.player_usable_fixture_at(loaded.player()).unwrap();
            let quote = if quote.label == selected.label {
                quote
            } else {
                loaded.cycle_player_shelf().unwrap()
            };
            let out = loaded.start_player_fixture_action(quote);
            assert!(out.accepted);
            assert_eq!(loaded.economy.spoilage.site_qty(site, item), before - 1);
            let remaining = loaded.economy.spoilage.site_stocks[&site].clone();
            loaded.populate_regional_living_world(64);
            assert_eq!(loaded.economy.spoilage.site_stocks[&site], remaining);
            assert_eq!(
                loaded.economy.accounts.balance(till),
                initial + bill.cost_cents + quote.cost_cents
            );
            assert_eq!(
                loaded
                    .routines
                    .venues
                    .diners
                    .iter()
                    .filter(|&&p| p == site)
                    .count(),
                1
            );
            assert_eq!(
                loaded
                    .ai_affordances()
                    .affordances_in_building(site)
                    .filter(|ad| ad.kind == Service::ShopCounter)
                    .count(),
                1
            );
        }
    }
}

#[test]
fn a_display_purchase_and_a_matching_counter_order_have_distinct_sources() {
    use crate::interaction_fx::InteractionVerb;
    for seed in [42, 573114, 731] {
        let mut w = Sandbox::new_region_version(seed, 300).unwrap();
        w.ensure_player_agent();
        w.economy.ensure_player_account(50_000);
        let candidates = sites(&w);
        let mut selection = None;
        'search: for &(door, shop) in &candidates {
            if shop.goods != ShopGoods::Groceries {
                continue;
            }
            visit(&mut w, &[(door, shop)], |_| true);
            for bin in w.active_stock() {
                let Some(item) = bin.stacks.iter().find_map(|stack| {
                    (stack.quantity > 0 && w.economy.spoilage.site_qty(shop.site, stack.item) > 0)
                        .then_some(stack.item)
                }) else {
                    continue;
                };
                for &(dx, dy, _) in &crate::nav::DIRS {
                    let side = Point::new(bin.at.point.x + dx, bin.at.point.y + dy);
                    let Some(route) = w.local_actor_path(AgentId(0), side) else {
                        continue;
                    };
                    for p in route {
                        step(&mut w, p);
                    }
                    if w.displayed_item(Some(bin.at), item).is_some() {
                        selection = Some((shop, bin.at, item));
                        break 'search;
                    }
                }
            }
        }
        let (shop, at, item) = selection.expect("a physical display with the same SKU as the till");
        let site = shop.site;
        let opening = w.player_cents();
        let shelf = |s: &Sandbox| {
            s.active_stock()
                .into_iter()
                .filter(|b| b.at == at)
                .flat_map(|b| b.stacks)
                .filter(|line| line.item == item)
                .map(|line| line.quantity)
                .sum::<u16>()
        };
        let before = shelf(&w);
        let units = w.economy.spoilage.site_qty(site, item);
        let owned = w.protagonist_item_count(item);
        let catalogue = w.ensure_sku_custody_seeded().clone();
        w.drain_interaction_fx().for_each(drop);
        w.economy
            .venue_demand
            .venues
            .get_mut(&site)
            .unwrap()
            .manual_closed = true;
        assert!(w.buy_displayed_item(Some(at), item).is_err());
        assert_eq!(w.player_cents(), opening);
        w.economy
            .venue_demand
            .venues
            .get_mut(&site)
            .unwrap()
            .manual_closed = false;
        let (_, price) = w.buy_displayed_item(Some(at), item).unwrap();
        assert_eq!(shelf(&w), before - 1);
        assert_eq!(w.economy.spoilage.site_qty(site, item), units);
        let paid = w.purchase_retail_item_for_agent(site, 0, item, 1).unwrap();
        assert_eq!(w.economy.spoilage.site_qty(site, item), units - 1);
        assert_eq!(shelf(&w), before - 1);
        assert_eq!(w.player_cents(), opening - price - paid);
        assert_eq!(w.protagonist_item_count(item), owned + 2);
        assert_eq!(w.sku_custody(), Some(&catalogue));
        assert_eq!(
            w.drain_interaction_fx()
                .filter(|e| e.verb == InteractionVerb::Purchase)
                .count(),
            2
        );
        for loaded in [
            w.restore_matching_binary(&w.to_binary().unwrap()).unwrap(),
            w.restore_matching_json(&w.to_json().unwrap()).unwrap(),
        ] {
            assert_eq!(shelf(&loaded), before - 1);
            assert_eq!(loaded.economy.spoilage.site_qty(site, item), units - 1);
            assert_eq!(loaded.protagonist_item_count(item), owned + 2);
        }
        w.agents.add_bag_item(AgentId(0), item, u16::MAX);
        assert!(w.purchase_retail_item_for_agent(site, 0, item, 1).is_err());
        assert_eq!(w.economy.spoilage.site_qty(site, item), units - 1);
        assert_eq!(w.player_cents(), opening - price - paid);
    }
}

#[test]
fn a_shopper_can_sell_their_own_goods_but_cannot_reach_into_the_till() {
    use crate::{
        agents::{AgentKinematic, AgentWarm},
        dialogue::{DialogueAction, DialogueOffer},
    };
    let mut w = Sandbox::new_region_version(42, 300).unwrap();
    w.ensure_player_agent();
    w.economy.ensure_player_account(50_000);
    let candidates = sites(&w);
    let program = visit(&mut w, &candidates, |p| p.goods == ShopGoods::Groceries);
    let desk = program.checkout.unwrap();
    let path = w.local_actor_path(AgentId(0), desk.customer).unwrap();
    let side = path.iter().rev().nth(1).copied().unwrap_or(w.player());
    order_at(&mut w, desk);
    let stable_id = 808_314;
    let visitor = w
        .agents
        .spawn(
            AgentKinematic {
                pos_x: side.x,
                pos_y: side.y,
                ..Default::default()
            },
            AgentWarm {
                stable_id,
                ..Default::default()
            },
        )
        .unwrap();
    let site = program.site;
    let item = w.counter_goods(site)[0].item;
    let business = AccountId::Business(site);
    let till = w.economy.accounts.balance(business);
    let before = w.player_cents();
    let reserve = w.economy.spoilage.site_stocks[&site].clone();
    let buy = DialogueAction::BuyItem { item, qty: 1 };
    assert!(
        w.interaction_menu_for(visitor)
            .unwrap()
            .offers
            .iter()
            .all(|o| !matches!(
                o,
                DialogueOffer::BuySell(_) | DialogueOffer::CounterOrder(_)
            ))
    );
    assert!(!w.execute_dialogue_action(visitor, buy).accepted);
    assert_eq!(w.player_cents(), before);
    w.agents.add_bag_item(visitor, item, 1);
    let offers = w.interaction_menu_for(visitor).unwrap().offers;
    assert!(offers.iter().any(|o|matches!(o,DialogueOffer::BuySell(q) if q.len()==1 && q[0].item==item && q[0].stock_qty==1)));
    w.agents.get_kinematic_mut(visitor).unwrap().level += 1;
    assert!(!w.execute_dialogue_action(visitor, buy).accepted);
    w.agents.get_kinematic_mut(visitor).unwrap().level -= 1;
    let sale = w.execute_dialogue_action(visitor, buy);
    assert!(sale.accepted && sale.cents_delta < 0);
    assert_eq!(w.player_cents(), before + sale.cents_delta);
    assert_eq!(w.agent_wallet_cents(stable_id), -sale.cents_delta);
    assert!(!w.execute_dialogue_action(visitor, buy).accepted);
    assert_eq!(w.economy.accounts.balance(business), till);
    assert_eq!(w.economy.spoilage.site_stocks[&site], reserve);
    assert_eq!(w.agent_bag_item_count(visitor, item), 0);
}
