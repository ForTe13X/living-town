use super::*;
use FacilityRole::*;
use SupplySkuFamily as S;
const MILL: Point = Point::new(12, 32);
const OVEN: Point = Point::new(13, 32);
const WEST: Point = Point::new(-21, 32);
const EAST: Point = Point::new(45, 32);
const SHOP: Point = Point::new(111, 90);

fn open(sites: &[(Point, FacilityRole)]) -> Sandbox {
    let mut w = Sandbox::new(731);
    w.ensure_player_agent();
    w.seed_economy_baseline(10_000);
    for &(site, role) in sites {
        w.register_economy_facility(site, role, None);
    }
    w
}

fn empty(w: &mut Sandbox, site: Point, family: S) -> u16 {
    w.economy
        .spoilage
        .consume_from_site(site, family.to_item_kind(), u16::MAX)
}

#[test]
fn producers_keep_their_ingredients_and_ship_co_products_in_address_order() {
    for reverse in [false, true] {
        let mut sites = [(MILL, Mill), (OVEN, Bakery), (WEST, Farm), (EAST, Farm)];
        if reverse {
            sites.reverse();
        }
        let mut w = open(&sites);
        for farm in [WEST, EAST] {
            w.pay_work_shift_wage(farm, 0, 4., Farm).expect("harvest");
        }
        assert!(w.step_offsite_factories(1) > 0);
        let remaining = w.economy.spoilage.site_qty(OVEN, ItemKind::CornGrain);
        assert_eq!(empty(&mut w, MILL, S::Flour), 16);
        w.register_economy_facility(MILL, Mill, Some(OVEN));
        w.step_economy_ticks(480);
        let order = w
            .economy
            .production
            .freight_orders
            .iter()
            .find(|o| o.dest == MILL && o.sku_family == S::Flour)
            .expect("grain on its way");
        assert_eq!(order.origin, WEST);
        assert_eq!(order.progress_01, 0.);
        assert_eq!(w.economy.spoilage.site_qty(MILL, ItemKind::CornGrain), 0);
        let qty = order.qty;
        w.economy.block_grocery_truck(MILL, true);
        w.economy
            .venue_demand
            .venues
            .get_mut(&WEST)
            .expect("west")
            .manual_closed = true;
        let other = w
            .maybe_enqueue_replenishment(OVEN, Bakery, S::Flour)
            .expect("second order");
        assert_eq!(other.origin, EAST);
        w.step_economy_ticks(480);
        assert_eq!(
            w.economy.spoilage.site_qty(OVEN, ItemKind::CornGrain),
            remaining + other.qty
        );
        assert_eq!(w.economy.spoilage.site_qty(MILL, ItemKind::CornGrain), 0);
        w.economy.block_grocery_truck(MILL, false);
        w.step_economy_ticks(480);
        assert_eq!(w.economy.spoilage.site_qty(MILL, ItemKind::CornGrain), qty);
        assert!(w.economy.spoilage.check_item_conservation().is_ok());
    }
}

#[test]
fn a_load_already_promised_stays_unavailable_through_a_blockade_and_reload() {
    for binary in [false, true] {
        let mut w = open(&[
            (WEST, Warehouse),
            (MILL, Mill),
            (OVEN, Bakery),
            (EAST, Warehouse),
        ]);
        empty(&mut w, WEST, S::Flour);
        w.economy
            .spoilage
            .seed_site_item(WEST, ItemKind::CornGrain, 5, false);
        let first = w
            .maybe_enqueue_replenishment(MILL, Mill, S::Flour)
            .expect("near depot");
        assert_eq!((first.origin, first.qty), (WEST, 5));
        w.economy.block_grocery_truck(MILL, true);
        w.step_economy_ticks(20);
        w = if binary {
            w.restore_matching_binary(&w.to_binary().expect("save trip"))
                .expect("reload")
        } else {
            w.restore_matching_json(&w.to_json().expect("save trip"))
                .expect("reload")
        };
        assert!(
            w.maybe_enqueue_replenishment(MILL, Mill, S::Flour)
                .is_none()
        );
        let next = w
            .maybe_enqueue_replenishment(OVEN, Bakery, S::Flour)
            .expect("second depot");
        assert_eq!(next.origin, EAST);
        assert_eq!(w.economy.spoilage.site_qty(WEST, ItemKind::CornGrain), 5);
        w.economy.block_grocery_truck(MILL, false);
        w.step_economy_ticks(240);
        assert_eq!(w.economy.spoilage.site_qty(WEST, ItemKind::CornGrain), 0);
        assert_eq!(w.economy.spoilage.site_qty(MILL, ItemKind::CornGrain), 21);
        assert!(w.economy.spoilage.check_item_conservation().is_ok());
    }
}

#[test]
fn gateway_returns_the_balance_of_an_import_and_bills_only_packages_that_fit() {
    let mut w = open(&[(SHOP, Grocery)]);
    let hs = S::Bread.hs_family_id();
    let available = |w: &Sandbox| w.economy.supply_engine.available_packages(hs, u16::MAX);
    let before = available(&w);
    let order = w
        .maybe_enqueue_replenishment(SHOP, Grocery, S::Bread)
        .expect("gateway order");
    let meta = w.economy.production.freight_meta[&order.id];
    assert!(meta.from_regional_gateway && order.qty > 3);
    assert_eq!(available(&w), before - order.qty);
    let have = w.economy.spoilage.site_qty(SHOP, ItemKind::Bread);
    w.economy
        .spoilage
        .record_produced(SHOP, ItemKind::Bread, u16::MAX - have - 3, false);
    let funds = |w: &Sandbox| w.economy.accounts.balance(AccountId::Business(SHOP));
    let balance = funds(&w);
    w.step_economy_ticks(500);
    assert_eq!(w.economy.spoilage.site_qty(SHOP, ItemKind::Bread), u16::MAX);
    assert_eq!(available(&w), before - 3);
    assert_eq!(
        balance - funds(&w),
        meta.wholesale_cents * 3 / i64::from(order.qty)
    );
    assert!(w.economy.spoilage.check_item_conservation().is_ok());
}

#[test]
fn a_grocery_dispatch_uses_its_stock_cover_and_the_actual_freight_clock() {
    let remote = Point::new(-2889, SHOP.y);
    let gateway = Point::new(SHOP.x - 96, SHOP.y - 96);
    let nearby = Point::new(SHOP.x - 24, SHOP.y);
    for (source, stock, ratio, expected) in [
        // With bread already on the shelf the local restock can arrive
        // before it runs out. An empty shelf needs the faster route.
        (remote, 50, 1., remote),
        (remote, 0, 1., gateway),
        // The same truck takes four times as long during a shortage of drivers.
        (remote, 50, 0., gateway),
        (nearby, 0, 1., nearby),
    ] {
        let mut w = open(&[(SHOP, Grocery), (source, Warehouse)]);
        let sku = S::Bread;
        let item = sku.to_item_kind();
        let hs = sku.hs_family_id();
        empty(&mut w, SHOP, sku);
        let e = &mut w.economy;
        e.spoilage.seed_site_item(SHOP, item, stock, false);
        e.labor_market.last_freight_staffing_ratio_01 = ratio;
        let regional_before = e.supply_engine.available_packages(hs, u16::MAX);
        let local_before = e.spoilage.site_qty(source, item);
        let order = Dispatch::survey(e)
            .send(e, 0, SHOP, Grocery, sku, Some(200))
            .expect("delivery");
        let meta = e.production.freight_meta[&order.id];
        let regional = expected == gateway;
        assert_eq!(order.origin, expected);
        assert_eq!(meta.from_regional_gateway, regional);
        assert_eq!(
            meta.duration_ticks,
            FreightReplenishmentOrder::travel_ticks(expected, SHOP)
        );
        assert_eq!(order.qty, if regional { 48 } else { local_before.min(48) });
        assert_eq!(
            regional_before - e.supply_engine.available_packages(hs, u16::MAX),
            if regional { order.qty } else { 0 }
        );
        let available = Outbound::from_manifest(&e.production).available(&e.spoilage, source, item);
        assert_eq!(
            local_before - available,
            if regional { 0 } else { order.qty }
        );
        assert_eq!(e.spoilage.site_qty(SHOP, item), stock);
        assert!(e.spoilage.check_item_conservation().is_ok());
    }
}

#[test]
fn a_local_truck_still_runs_when_the_regional_market_is_empty() {
    let remote = Point::new(-2889, SHOP.y);
    let mut w = open(&[(SHOP, Grocery), (remote, Warehouse)]);
    empty(&mut w, SHOP, S::Milk);
    let e = &mut w.economy;
    e.supply_engine
        .take_packages(S::Milk.hs_family_id(), u16::MAX);
    let order = Dispatch::survey(e)
        .send(e, 0, SHOP, Grocery, S::Milk, Some(200))
        .expect("depot stock");
    assert_eq!(order.origin, remote);
    assert_eq!(e.production.freight_meta[&order.id].duration_ticks, 240);
}
