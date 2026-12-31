use super::*;

#[test]
fn last_dispatch_bridges_closing_and_can_only_change_an_errand_until_delivery() {
    let (open, close) = FacilityRole::Grocery.open_hours();
    assert_eq!(closed_portions(open), 0);
    assert_eq!(closed_portions(close - 61), 0);
    assert_eq!(closed_portions(close - 60), 1);
    let mut w = Sandbox::new_region_version(42, 300).expect("grocery district");
    w.populate_regional_living_world(128);
    let h = w
        .households
        .households
        .iter()
        .find(|h| {
            w.economy
                .grocery_sites
                .iter()
                .all(|&s| distance(s, h.home.point) > 1000)
        })
        .expect("remote home");
    let (id, at, n) = (h.id, h.home, h.members.len() as u16);
    for food in ItemKind::meal_items() {
        w.economy
            .spoilage
            .consume_from_site(at.point, food, u16::MAX);
    }
    w.economy
        .spoilage
        .seed_site_item(at.point, ItemKind::Bread, n * 3, false);
    let buyer = AccountId::Household(id);
    let cash = w.economy.accounts.balance(buyer);
    w.set_clock_minute_of_day(close - 120);
    w.schedule_home_orders(0);
    assert!(!w.expected_pantry_orders().contains_key(&id));
    w.set_clock_minute_of_day(close - 60);
    w.schedule_home_orders(60);
    let (slow, count) = w.expected_pantry_orders()[&id];
    assert!(count > 0 && count <= n);
    assert_eq!(w.economy.spoilage.meal_units(at.point), u32::from(n) * 3);
    assert_eq!(w.economy.accounts.balance(buyer), cash);
    w.economy.block_grocery_truck(at.point, true);
    assert!(!w.expected_pantry_orders().contains_key(&id));
    w.economy.block_grocery_truck(at.point, false);
    w.economy.labor_market.last_freight_staffing_ratio_01 = 1.5;
    let (fast, _) = w.expected_pantry_orders()[&id];
    assert!(fast <= slow && fast > 0);
    let loaded = w
        .restore_matching_binary(&w.to_binary().expect("save freight"))
        .expect("resume freight");
    assert_eq!(loaded.expected_pantry_orders(), w.expected_pantry_orders());
    w.step_economy_ticks(1200);
    assert!(w.economy.spoilage.meal_units(at.point) > u32::from(n) * 3);
    assert!(w.economy.accounts.balance(buyer) < cash);
    assert!(w.economy.spoilage.check_item_conservation().is_ok());
}

fn dispatch(seed: u64) -> (Sandbox, FreightReplenishmentOrder, HomeDelivery) {
    let mut w = Sandbox::new_region_version(seed, 300).expect("district world");
    w.populate_regional_living_world(128);
    w.set_clock_minute_of_day(12 * 60);
    let home = w
        .households
        .households
        .iter()
        .find(|h| {
            w.economy
                .grocery_sites
                .iter()
                .all(|&s| distance(s, h.home.point) > 1000)
        })
        .expect("remote household")
        .home;
    let supplies = w.economy.spoilage.site_stocks[&home.point].clone();
    for (item, qty) in supplies {
        if item.is_food() {
            w.economy.spoilage.consume_from_site(home.point, item, qty);
        }
    }
    w.schedule_home_orders(0);
    w.schedule_home_orders(0);
    let p = &w.economy.production;
    let orders: Vec<_> = p
        .freight_orders
        .iter()
        .copied()
        .filter(|o| o.dest == home.point)
        .collect();
    assert_eq!(orders.len(), 1);
    let order = orders[0];
    assert!(order.qty >= 3);
    assert!(w.economy.grocery_sites.contains(&order.origin));
    let recipient = p.freight_meta[&order.id]
        .home
        .expect("dispatch for an occupied home");
    assert_eq!(recipient.address, home);
    let ledger = &mut w.economy.production;
    // Elapse half the transit time, then close the destination.
    assert!(
        ledger
            .advance_freight_orders(120, &[])
            .iter()
            .all(|(o, _)| o.id != order.id)
    );
    w.economy.block_grocery_truck(home.point, true);
    (w, order, recipient)
}

#[test]
fn home_delivery_keeps_its_lease_and_unit_price_and_bills_only_the_remaining_stock() {
    for seed in [42, 573114, 731] {
        let (w, order, h) = dispatch(seed);
        let item = h.cargo(order.sku_family);
        let buyer = AccountId::Household(h.household);
        let before = w.economy.accounts.balance(buyer);
        let json = w
            .restore_matching_json(&w.to_json().expect("save order as JSON"))
            .expect("reload JSON order");
        let binary = w
            .restore_matching_binary(&w.to_binary().expect("save binary order"))
            .expect("reload binary order");
        for mut s in [w, json, binary] {
            let progress = |s: &Sandbox| {
                s.economy
                    .production
                    .freight_orders
                    .iter()
                    .find(|o| o.id == order.id)
                    .map(|o| o.progress_01)
            };
            let old = progress(&s).expect("shipment in transit");
            assert!(old > 0.0 && old < 1.0);
            s.step_economy_ticks(61);
            assert_eq!(progress(&s), Some(old));
            assert_eq!(s.economy.accounts.balance(buyer), before);
            assert_eq!(s.economy.spoilage.site_qty(order.dest, item), 0);
            s.economy.block_grocery_truck(order.dest, false);
            let quantity = s.economy.spoilage.site_qty(order.origin, item);
            s.economy
                .spoilage
                .consume_from_site(order.origin, item, quantity - 2);
            s.economy
                .prices
                .multipliers_bps
                .insert((order.origin, item), 18_000);
            let shop = AccountId::Business(order.origin);
            let till = s.economy.accounts.balance(shop);
            // Carry the order up to the final tick without a second market cycle.
            let ledger = &mut s.economy.production;
            assert!(
                ledger
                    .advance_freight_orders(119, &[])
                    .iter()
                    .all(|(o, _)| o.id != order.id)
            );
            s.step_economy_ticks(10);
            assert_eq!(progress(&s), None);
            assert_eq!(s.economy.accounts.balance(buyer), before - 2 * h.unit_cents);
            assert_eq!(s.economy.accounts.balance(shop), till + 2 * h.unit_cents);
            assert_eq!(s.economy.spoilage.site_qty(order.origin, item), 0);
            assert_eq!(s.economy.spoilage.site_qty(order.dest, item), 2);
            assert!(s.economy.spoilage.check_item_conservation().is_ok());
        }
    }
}

#[test]
fn a_long_route_replaces_a_full_but_expiring_pantry_before_the_gap() {
    let mut w = Sandbox::new_region_version(42, 300).expect("region");
    w.populate_regional_living_world(128);
    w.set_clock_minute_of_day(8 * 60);
    let h = w
        .households()
        .iter()
        .find(|h| {
            w.economy
                .grocery_sites
                .iter()
                .all(|&s| distance(s, h.home.point) > 2_000)
                && h.members.len() >= 2
        })
        .expect("family outside the service town");
    let (id, dest, mouths) = (h.id, h.home.point, h.members.len() as u16);
    let demand = (mouths * 4).min(24);
    let buyer = AccountId::Household(id);
    let before = w.economy.accounts.balance(buyer);
    let origin = w.economy.grocery_sites[0];
    for food in ItemKind::meal_items() {
        w.economy.spoilage.consume_from_site(dest, food, u16::MAX);
    }
    w.economy.labor_market.last_freight_staffing_ratio_01 = 0.;
    w.economy
        .spoilage
        .seed_site_item(dest, ItemKind::SaladGreens, demand, false);
    w.economy
        .spoilage
        .seed_site_item(origin, ItemKind::Apple, 128, true);
    // The initial portions will survive this trip. Nothing is ordered.
    w.schedule_home_orders(0);
    assert!(!w.expected_pantry_orders().contains_key(&id));
    let batch = w
        .economy
        .spoilage
        .batches
        .iter_mut()
        .find(|b| b.site == dest && b.item == ItemKind::SaladGreens)
        .expect("greens");
    // At minimum staffing a distant route takes 960 ticks. At the
    // handover boundary expired stock leaves before incoming cargo.
    batch.decay_units = batch.limit_units - 960 * 4;
    let prior = w
        .economy
        .spoilage
        .spoiled_items
        .get(&ItemKind::SaladGreens)
        .copied()
        .unwrap_or(0);
    w.schedule_home_orders(60);
    w.schedule_home_orders(120);
    let orders: Vec<_> = w
        .economy
        .production
        .freight_orders
        .iter()
        .filter(|o| o.dest == dest)
        .collect();
    assert_eq!(orders.len(), 1);
    let order = *orders[0];
    let home = w.economy.production.freight_meta[&order.id]
        .home
        .expect("lease");
    let item = home.cargo(order.sku_family);
    assert!(item.ready_to_eat());
    assert_eq!(w.expected_pantry_orders()[&id], (960, demand));
    assert_eq!(w.economy.accounts.balance(buyer), before);
    assert_eq!(w.economy.spoilage.ready_servings(dest), u32::from(demand));
    let mut resumed = w
        .restore_matching_binary(&w.to_binary().expect("save"))
        .expect("reload");
    resumed.step_economy_ticks(960);
    let e = &resumed.economy;
    assert!(e.spoilage.spoiled_items[&ItemKind::SaladGreens] >= prior + u64::from(demand));
    assert_eq!(e.spoilage.site_qty(dest, item), demand);
    assert_eq!(
        e.accounts.balance(buyer),
        before - home.unit_cents * i64::from(demand)
    );
    assert!(e.spoilage.check_item_conservation().is_ok());
}

/// Take the unit's fridge out of service while leaving another one in
/// the building. The test controls the fault independently of seed density.
fn remove_one_fridge(w: &mut Sandbox, same_storey: bool) -> Point {
    let (next, mut records) = w.ai_affordances().snapshot_parts();
    let (home, keys) = w
        .households()
        .iter()
        .find_map(|h| {
            let id = h.members[0].agent;
            let mut private = Vec::new();
            let mut other = false;
            for a in w
                .ai_affordances()
                .affordances_in_building(h.building)
                .filter(|a| a.kind == AffordanceKind::Fridge)
            {
                if w.resident_at_home(id, a.standing().unwrap_or(a.at)) {
                    private.push(a.id);
                } else if !same_storey || a.at.level == h.home.level {
                    other = true;
                }
            }
            (other && !private.is_empty() && w.building_has_power(h.building))
                .then_some((h.home.point, private))
        })
        .expect("separate kitchens in one building");
    records.retain(|a| !keys.contains(&a.id));
    w.ai_affordances_mut().restore_parts(next, records);
    w.reconcile_home_storage();
    home
}

#[test]
fn older_saves_correct_the_chilling_rate_without_rewriting_food_age() {
    let region = worldgen::regional::RegionalWorld::load_or_build_cached(42, 400).expect("region");
    let start = region.non_grid_start_point();
    let mut w = Sandbox::from_region_at(region, start).expect("occupied town");
    w.populate_regional_living_world(48);
    let ambient = remove_one_fridge(&mut w, false);
    let occupied = w
        .households()
        .iter()
        .find(|h| w.has_home_fridge(h.members[0].agent))
        .expect("a second refrigerated lease")
        .home
        .point;
    w.step_economy_ticks(15);
    assert_eq!(milk_at(&w, ambient), (false, 60));
    assert_eq!(milk_at(&w, occupied), (true, 15));
    // A pre-migration save allowed powered homes to count a fridge
    // through a wall. Correct only its future rate of decay.
    for lot in &mut w.economy.spoilage.batches {
        if lot.site == ambient && lot.item == ItemKind::Milk {
            lot.refrigerated = true;
        }
    }
    let mut old: serde_json::Value =
        serde_json::from_str(&w.to_json().expect("save")).expect("parse");
    // Revision 3 refits the town from its installed furniture, including
    // the missing fridge. Revision 12 retains those bindings but still
    // migrates cooling. Both must preserve the age of the existing milk.
    for (revision, restored_fridge, next_age) in [(3, true, 62), (12, false, 68)] {
        old["living_world"]["department_revision"] = serde_json::json!(revision);
        let mut restored = w
            .restore_matching_json(&old.to_string())
            .expect("legacy cooling");
        assert_eq!(
            milk_at(&restored, ambient),
            (restored_fridge, 60),
            "revision {revision}"
        );
        assert_eq!(milk_at(&restored, occupied), (true, 15));
        restored.step_economy_ticks(2);
        assert_eq!(milk_at(&restored, ambient), (restored_fridge, next_age));
        assert_eq!(milk_at(&restored, occupied), (true, 17));
    }
}

#[test]
fn the_same_supplier_can_send_different_items_to_warm_and_chilled_homes() {
    let mut w = Sandbox::new_region_version(42, 300).expect("district");
    w.populate_regional_living_world(128);
    remove_one_fridge(&mut w, true);
    w.set_clock_minute_of_day(9 * 60);
    let origin = w.economy.grocery_sites[0];
    let homes = [true, false].map(|cold| {
        w.households()
            .iter()
            .position(|h| {
                w.has_home_fridge(h.members[0].agent) == cold && w.building_has_power(h.building)
            })
            .expect("lease with the requested storage")
    });
    for site in homes
        .map(|i| w.households()[i].home.point)
        .into_iter()
        .chain([origin])
    {
        for item in ItemKind::meal_items() {
            w.economy.spoilage.consume_from_site(site, item, u16::MAX);
        }
    }
    w.economy.labor_market.last_freight_staffing_ratio_01 = 1.;
    for item in [ItemKind::SaladGreens, ItemKind::Apple] {
        w.economy.spoilage.seed_site_item(origin, item, 96, true);
    }
    let age = |w: &mut Sandbox, left: u64| {
        let b = w
            .economy
            .spoilage
            .batches
            .iter_mut()
            .find(|b| b.site == origin && b.item == ItemKind::SaladGreens)
            .expect("greens");
        b.decay_units = b.limit_units - left;
    };
    let choose = |w: &Sandbox| {
        let plan = planning::Forecast::new(w, 9 * 60, vec![origin]);
        homes.map(|i| {
            plan.select(w, &w.households()[i], &Outbound::default())
                .expect("basket")
                .item
        })
    };
    age(&mut w, 2200);
    assert_eq!(choose(&w), [ItemKind::SaladGreens, ItemKind::Apple]);
    // An expired pickup cannot be revived by a cold destination.
    age(&mut w, 3);
    assert_eq!(choose(&w), [ItemKind::Apple; 2]);
    assert!(w.economy.production.freight_orders.is_empty());
}

fn milk_at(w: &Sandbox, home: Point) -> (bool, u64) {
    let lot = w
        .economy
        .spoilage
        .batches
        .iter()
        .find(|b| b.site == home && b.item == ItemKind::Milk)
        .expect("milk");
    (lot.refrigerated, lot.decay_units)
}

#[test]
fn orders_and_cooling_require_a_working_side_inside_the_lease() {
    let mut w = Sandbox::new_region_version(42, 300).expect("mixed housing");
    w.populate_regional_living_world(48);
    let lost = remove_one_fridge(&mut w, true);
    w.set_clock_minute_of_day(12 * 60);
    let equipped = w
        .households()
        .iter()
        .find(|h| w.can_prepare_delivery(h.members[0].agent, ItemKind::Egg))
        .expect("working kitchen");
    let (occupied, actor, n) = (
        equipped.home.point,
        equipped.members[0].agent,
        equipped.members.len() as u16,
    );
    let unserved = w
        .households()
        .iter()
        .find(|h| {
            !w.has_home_fridge(h.members[0].agent)
                && w.ai_affordances()
                    .affordances_in_building(h.building)
                    .any(|a| a.at.level == h.home.level && a.kind == AffordanceKind::Fridge)
        })
        .expect("a listed fridge without an approach in this unit");
    let (ambient, other) = (unserved.home.point, unserved.members[0].agent);
    assert_eq!(ambient, lost);
    assert!(!w.can_prepare_delivery(other, ItemKind::Egg));
    assert!(w.can_prepare_delivery(other, ItemKind::Apple));
    w.step_economy_ticks(8);
    assert_eq!(milk_at(&w, occupied), (true, 8));
    assert_eq!(milk_at(&w, ambient), (false, 32));
    w.set_district_power(None, false);
    assert!(!w.can_prepare_delivery(actor, ItemKind::Egg));
    w.step_economy_ticks(7);
    assert_eq!(milk_at(&w, occupied), (true, 36));
    assert_eq!(milk_at(&w, ambient), (false, 60));
    w.set_district_power(None, true);
    w.set_district_water(None, false);
    assert!(!w.can_prepare_delivery(actor, ItemKind::PastaPack));
    assert!(w.can_prepare_delivery(actor, ItemKind::Egg));
    w.set_district_water(None, true);
    let binary = w.to_binary().expect("thermal history");
    let mut loaded = w.restore_matching_binary(&binary).expect("cold restart");
    loaded.step_economy_ticks(5);
    assert_eq!(milk_at(&loaded, occupied), (true, 41));
    assert_eq!(milk_at(&loaded, ambient), (false, 80));

    let shop = w.economy.grocery_sites[0];
    for at in w
        .economy
        .grocery_sites
        .iter()
        .copied()
        .chain([ambient, occupied])
    {
        for item in ItemKind::meal_items() {
            w.economy.spoilage.consume_from_site(at, item, u16::MAX);
        }
    }
    w.economy
        .spoilage
        .seed_site_item(occupied, ItemKind::Egg, n * 4 - 1, true);
    w.economy
        .spoilage
        .seed_site_item(shop, ItemKind::Egg, 64, true);
    w.schedule_home_orders(60);
    let orders = &w.economy.production.freight_orders;
    assert!(orders.iter().all(|o| o.dest != ambient));
    assert_eq!(
        orders
            .iter()
            .find(|o| o.dest == occupied)
            .expect("one raw slot")
            .qty,
        1
    );
    w.economy
        .spoilage
        .seed_site_item(shop, ItemKind::Apple, 64, false);
    w.schedule_home_orders(120);
    let e = &w.economy.production;
    let o = e
        .freight_orders
        .iter()
        .find(|o| o.dest == ambient)
        .expect("ready delivery");
    assert_eq!(
        e.freight_meta[&o.id]
            .home
            .expect("lease")
            .cargo(o.sku_family),
        ItemKind::Apple
    );
}

#[test]
fn a_different_lease_or_an_empty_supplier_cannot_be_charged() {
    let (mut w, order, h) = dispatch(573114);
    let payer = AccountId::Household(h.household);
    let before = w.economy.accounts.balance(payer);
    let mut wrong = h;
    wrong.address.level += 1;
    w.receive_home_order(order, wrong, 0);
    assert_eq!(w.economy.accounts.balance(payer), before);

    let item = h.cargo(order.sku_family);
    w.economy
        .spoilage
        .consume_from_site(order.origin, item, u16::MAX);
    w.receive_home_order(order, h, 0);
    assert_eq!(w.economy.accounts.balance(payer), before);
    assert_eq!(w.economy.spoilage.site_qty(order.dest, item), 0);

    // A wholesale truck with a depleted local source follows the same rule.
    w.economy
        .spoilage
        .consume_from_site(order.origin, order.sku_family.to_item_kind(), u16::MAX);
    let dest = w
        .economy
        .grocery_sites
        .iter()
        .copied()
        .find(|&s| s != order.origin)
        .expect("another grocery");
    let ledger = &mut w.economy.production;
    let o = ledger
        .enqueue_freight_order(order.origin, dest, order.sku_family, 6, 0, 600, false)
        .expect("reserve replacement freight");
    ledger
        .freight_orders
        .iter_mut()
        .find(|a| a.id == o.id)
        .expect("pending replacement order")
        .progress_01 = 0.999;
    let buyer = AccountId::Business(dest);
    let cash = w.economy.accounts.balance(buyer);
    w.step_economy_ticks(10);
    assert!(!w.economy.production.freight_meta.contains_key(&o.id));
    assert_eq!(w.economy.accounts.balance(buyer), cash);
    assert!(w.economy.spoilage.check_item_conservation().is_ok());
}

#[test]
fn a_family_can_receive_eggs_or_apples_without_billing_for_milk_or_greens() {
    for (seed, item) in [(42, ItemKind::Egg), (573114, ItemKind::Apple)] {
        let mut w = Sandbox::new_region_version(seed, 300).expect("grocery district");
        w.populate_regional_living_world(48);
        w.set_clock_minute_of_day(12 * 60);
        let h = w
            .households
            .households
            .iter()
            .find(|h| w.can_prepare_delivery(h.members[0].agent, ItemKind::Egg))
            .expect("lease with a usable kitchen");
        let home = h.home.point;
        let buyer = AccountId::Household(h.id);
        let shop = w.economy.grocery_sites[0];
        for site in w.economy.grocery_sites.iter().copied().chain([home]) {
            for food in ItemKind::meal_items() {
                w.economy.spoilage.consume_from_site(site, food, u16::MAX);
            }
        }
        w.economy
            .spoilage
            .seed_site_item(home, ItemKind::Tea, 48, false);
        assert_eq!(w.economy.spoilage.meal_units(home), 0);
        w.economy.spoilage.seed_site_item(shop, item, 3, false);
        w.economy.spoilage.advance_spoilage(60, |_| true);
        w.schedule_home_orders(0);
        let ledger = &w.economy.production;
        let order = *ledger
            .freight_orders
            .iter()
            .find(|o| o.dest == home)
            .expect("order for the equipped home");
        let meta = ledger.freight_meta[&order.id];
        let delivery = meta.home.expect("leaseholder and cargo");
        assert_eq!(delivery.item, Some(item));
        assert_eq!(order.qty, 3);
        let representative = order.sku_family.to_item_kind();
        assert_ne!(representative, item);
        let mut bad = delivery;
        bad.item = Some(ItemKind::Bread);
        assert!(!bad.agrees_with(&order, &meta));
        let before = w.economy.accounts.balance(buyer);
        w.economy
            .spoilage
            .seed_site_item(shop, representative, 7, true);
        let binary = w
            .restore_matching_binary(&w.to_binary().expect("binary manifest"))
            .expect("restore binary manifest");
        let json = w
            .restore_matching_json(&w.to_json().expect("JSON manifest"))
            .expect("restore JSON manifest");
        let mut overdue = w
            .restore_matching_json(&w.to_json().expect("booked cargo"))
            .expect("dispatch");
        let batch = overdue
            .economy
            .spoilage
            .batches
            .iter_mut()
            .find(|b| b.site == shop && b.item == item)
            .expect("remaining lot");
        batch.decay_units = batch.limit_units - 8;
        overdue.step_economy_ticks(2400);
        assert_eq!(overdue.economy.spoilage.site_qty(home, item), 0);
        assert_eq!(overdue.economy.accounts.balance(buyer), before);
        assert!(overdue.economy.spoilage.check_item_conservation().is_ok());
        for mut s in [w, binary, json] {
            let reserved = Outbound::from_manifest(&s.economy.production);
            assert_eq!(reserved.available(&s.economy.spoilage, shop, item), 0);
            assert_eq!(
                reserved.available(&s.economy.spoilage, shop, representative),
                7
            );
            s.step_economy_ticks(2400);
            assert_eq!(s.economy.spoilage.site_qty(shop, representative), 7);
            assert_eq!(s.economy.spoilage.site_qty(home, item), 3);
            assert_eq!(
                s.economy.accounts.balance(buyer),
                before - 3 * delivery.unit_cents
            );
            let moved = s
                .economy
                .spoilage
                .batches
                .iter()
                .find(|b| b.site == home && b.item == item)
                .expect("delivered perishable batch");
            // Unrefrigerated at the shop for 60 + 2,400 minutes. The
            // powered fridge at the home only starts at handover.
            assert_eq!(
                (moved.qty, moved.decay_units, moved.refrigerated),
                (3, 4 * (60 + 2400), true)
            );
            assert!(s.economy.spoilage.check_item_conservation().is_ok());
        }
    }
}
