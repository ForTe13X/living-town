use super::*;
use crate::economy::{AccountId, SupplySkuFamily};
use crate::stock::ItemKind;
use worldgen::regional::TransectZone;

fn in_business() -> (Sandbox, Point) {
    let mut world = Sandbox::new(42);
    let shop = world.player();
    let role = FacilityRole::Grocery;
    world.routines.facility_roles.insert(shop, role);
    world.register_economy_facility(shop, role, None);
    let e = &mut world.economy;
    e.ensure_player_account(25000);
    e.venue_demand.record_visit(shop, role, 2, 765);
    e.venue_demand.record_stockout(shop, role, 3);
    e.venue_demand.venues.get_mut(&shop).unwrap().manual_closed = true;
    e.production.record_completed_shift_hours(shop, role, 4.25);
    e.production.total_wages_paid_cents = 4250;
    e.labor_market.facility_wage_bps.insert(shop, 11100);
    e.labor_market.facility_urgency_01.insert(shop, 0.375);
    e.labor_market.active_tickets.insert((shop, 2), 9);
    e.labor_market.last_relocation_tick.insert(81, 325);
    e.labor_market.last_pension_settlement_day = 3;
    e.labor_market
        .vacant_dwellings
        .push(crate::urban_demographics::DwellingOffer {
            building: Point::new(shop.x + 2, shop.y),
            bedrooms: 2,
            monthly_rent_usd: 723.25,
            transect: TransectZone::T3SubUrban,
            dist_transit_m: 149.0,
            dist_school_m: 40.0,
            dist_park_m: 20.0,
            culture_tag: 7,
        });
    e.cached_regional_tariff_bps = 125;
    e.last_custody_day = 2;
    e.last_rent_settlement_day = 3;
    for _ in 0..7 {
        e.supply_engine.step_day(None);
        e.last_regional_day += 1;
    }
    let drained = e
        .spoilage
        .consume_from_site(shop, ItemKind::Bread, u16::MAX);
    assert!(drained > 0);
    let order = world
        .maybe_enqueue_replenishment(shop, role, SupplySkuFamily::Bread)
        .unwrap();
    assert!(world.economy.production.freight_meta[&order.id].from_regional_gateway);
    assert!(
        world
            .economy
            .production
            .advance_freight_orders(5, &[])
            .is_empty()
    );
    (world, shop)
}

#[test]
fn both_formats_resume_the_same_consignment_market_and_closed_shop() {
    let (mut world, shop) = in_business();
    let json = world.to_json().unwrap();
    let mut text = world.restore_matching_json(&json).unwrap();
    let mut packed = world
        .restore_matching_binary(&world.to_binary().unwrap())
        .unwrap();
    let opening = BusinessSnapshot::capture(&world.economy);
    let delivery = world.economy.production.freight_orders[0];
    assert!(delivery.progress_01 > 0.0);
    let mut endings = Vec::new();
    for w in [&mut world, &mut text, &mut packed] {
        assert_eq!(BusinessSnapshot::capture(&w.economy), opening);
        assert!(
            w.maybe_enqueue_replenishment(shop, FacilityRole::Grocery, SupplySkuFamily::Bread)
                .is_none()
        );
        assert_eq!(w.economy.spoilage.site_qty(shop, ItemKind::Bread), 0);
        w.step_economy_ticks(1000);
        assert_eq!(w.economy.production.total_freight_deliveries_completed, 1);
        assert_eq!(
            w.economy.spoilage.site_qty(shop, ItemKind::Bread),
            delivery.qty
        );
        assert!(
            w.purchase_retail_item_for_agent(shop, 0, ItemKind::Bread, 1)
                .is_err()
        );
        w.economy
            .venue_demand
            .venues
            .get_mut(&shop)
            .unwrap()
            .manual_closed = false;
        let paid = w
            .purchase_retail_item_for_agent(shop, 0, ItemKind::Bread, 1)
            .unwrap();
        assert_eq!(
            w.economy.spoilage.site_qty(shop, ItemKind::Bread),
            delivery.qty - 1
        );
        for _ in 0..10 {
            w.economy.supply_engine.step_day(None);
        }
        let e = &w.economy;
        endings.push((
            BusinessSnapshot::capture(e),
            e.accounts.balances.clone(),
            paid,
        ));
    }
    assert_eq!(endings[0], endings[1]);
    assert_eq!(endings[0], endings[2]);
}

#[test]
fn old_role_tables_recover_without_a_second_opening_grant() {
    let (world, shop) = in_business();
    let mut value: serde_json::Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    let lost = value["living_world"]
        .as_object_mut()
        .unwrap()
        .remove("businesses");
    assert!(lost.is_some());
    let restored = world.restore_matching_json(&value.to_string()).unwrap();
    let e = restored.economy();
    assert_eq!(e.production.role_of(shop), Some(FacilityRole::Grocery));
    assert_eq!(e.venue_demand.venues[&shop].role, FacilityRole::Grocery);
    assert_eq!(
        e.accounts.total_cents_issued,
        world.economy.accounts.total_cents_issued
    );
    assert_eq!(
        e.accounts.balances[&AccountId::Business(shop)],
        world.economy.accounts.balances[&AccountId::Business(shop)]
    );
    assert_eq!(e.spoilage.site_qty(shop, ItemKind::Bread), 0);
}

#[test]
fn reject_duplicate_addresses_mismatched_markets_and_dangling_orders() {
    let (world, _) = in_business();
    let saved: serde_json::Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    for path in ["roles", "freight_meta", "markets"] {
        let mut value = saved.clone();
        let state = &mut value["living_world"]["businesses"];
        match path {
            "roles" => {
                let roles = state[path].as_array_mut().unwrap();
                roles.push(roles[0].clone());
            }
            "markets" => state[path]["inv"] = serde_json::json!([]),
            _ => state[path] = serde_json::json!([]),
        }
        assert!(
            world.restore_matching_json(&value.to_string()).is_err(),
            "{path}"
        );
    }
}
