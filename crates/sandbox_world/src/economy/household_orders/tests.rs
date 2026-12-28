use super::*;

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
        let item = order.sku_family.to_item_kind();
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
fn a_different_lease_or_an_empty_supplier_cannot_be_charged() {
    let (mut w, order, h) = dispatch(573114);
    let payer = AccountId::Household(h.household);
    let before = w.economy.accounts.balance(payer);
    let mut wrong = h;
    wrong.address.level += 1;
    w.receive_home_order(order, wrong, 0);
    assert_eq!(w.economy.accounts.balance(payer), before);

    let item = order.sku_family.to_item_kind();
    w.economy
        .spoilage
        .consume_from_site(order.origin, item, u16::MAX);
    w.receive_home_order(order, h, 0);
    assert_eq!(w.economy.accounts.balance(payer), before);
    assert_eq!(w.economy.spoilage.site_qty(order.dest, item), 0);

    // A wholesale truck with a depleted local source follows the same rule.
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
