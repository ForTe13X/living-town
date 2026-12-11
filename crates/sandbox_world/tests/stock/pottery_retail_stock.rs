#[allow(unused_imports)]
use crate::common::indoor_walk;
#[allow(unused_imports)]
use crate::common::pottery_visit;
#[allow(unused_imports)]
use crate::common::shop_stock_visit;
#[allow(unused_imports)]
use crate::common::venue_walk;

use sandbox_world::{
    Sandbox,
    stock::{ItemKind, StockContainer, pottery_display_recipe},
};
use serde_json::{Value, json};
use worldgen::{
    PropSlot,
    regional::{PotteryProgram, PotteryShop, RegionalWorld},
    storeys::StoreyPosition,
};

fn enter(seed: u64, version: u32, program: PotteryProgram) -> (Sandbox, PotteryShop) {
    let region = RegionalWorld::with_version(seed, version).unwrap();
    let shop = region
        .pottery_shops()
        .find(|s| s.program == program)
        .unwrap()
        .clone();
    let mut world = Sandbox::from_region_at(region, shop.street_to_door[0]).unwrap();
    venue_walk::follow(&mut world, &shop.street_to_door[1..]);
    (world, shop)
}

fn bin(world: &Sandbox, at: StoreyPosition) -> StockContainer {
    world
        .active_stock()
        .into_iter()
        .find(|s| s.at == at)
        .unwrap()
}

fn grade(slot: PropSlot) -> StoreyPosition {
    StoreyPosition {
        point: slot.point,
        level: 0,
    }
}

#[test]
fn table_cannot_overfill_even_after_a_conserved_edit_and_cold_load() {
    let visit = shop_stock_visit::visit(42, 64, PotteryProgram::Production, None).unwrap();
    let mut w = Sandbox::from_json(&visit.saves["table-stocked"]).unwrap();
    let sandbox_world::WorldSource::Region(region) = w.worldgen() else {
        unreachable!()
    };
    let shop = region
        .pottery_shop(w.active_building_plan().unwrap().id)
        .unwrap()
        .clone();
    let floor = w.active_interior().unwrap().floor(0).unwrap().clone();
    let table: StoreyPosition =
        serde_json::from_value(visit.report["cycles"]["table"]["bin"].clone()).unwrap();
    let slot = *shop
        .entrance_tables
        .iter()
        .flatten()
        .find(|s| s.point == table.point)
        .unwrap();
    let original = bin(&w, table);
    let total: u16 = original.stacks.iter().map(|s| s.quantity).sum();
    assert_eq!(original.capacity(), 4);
    assert_eq!(total, 3);
    let source = shop.wares[1];
    let item = ItemKind::GlazedBowl;
    pottery_visit::walk(&mut w, &floor, PotteryShop::working_side(source)).unwrap();
    assert!(w.take_item(grade(source), item));
    assert!(w.take_item(grade(source), item));
    pottery_visit::walk(&mut w, &floor, PotteryShop::working_side(slot)).unwrap();
    assert!(w.put_item(table, item));
    assert!(!bin(&w, table).has_space());
    let full = w.to_json().unwrap();
    assert!(!w.put_item(table, item));
    assert_eq!(full, w.to_json().unwrap());

    let cold = Sandbox::from_json(&full).unwrap();
    assert_eq!(full, cold.to_json().unwrap());
    assert!(!bin(&cold, table).has_space());
    assert_eq!(
        cold.inventory()
            .iter()
            .find(|s| s.item == item)
            .unwrap()
            .quantity,
        1
    );
    let mut over: Value = serde_json::from_str(&full).unwrap();
    let edited = over["stock"]["changes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| e["at"] == json!(table))
        .unwrap();
    assert_eq!(edited["quantities"]["glazed_bowl"], 1);
    edited["quantities"]["glazed_bowl"] = json!(2);
    let bag = over["stock"]["pocket"].as_array_mut().unwrap();
    assert_eq!(bag.len(), 1);
    assert_eq!(bag[0], json!({"item":"glazed_bowl","quantity":1}));
    bag.clear();
    assert!(w.restore_json(&over.to_string()).is_err());
}

#[test]
fn heldout_customer_keeps_the_selected_bowl_at_checkout_and_all_cases_restore() {
    let v = shop_stock_visit::visit(170219, 64, PotteryProgram::Production, None).unwrap();
    let receipt = &v.report["customer"];
    assert_eq!(receipt["item"], "glazed_bowl");
    let events = receipt["events"].as_array().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["person"]["id"], events[1]["person"]["id"]);
    for (deliveries, event) in events.iter().enumerate() {
        assert_eq!(event["person"]["carrying"], "glazed_bowl");
        assert_eq!(event["person"]["deliveries"], json!(deliveries));
    }
    assert_eq!(v.report["cold_replay_ticks"], 24);
    for (label, limit) in [("tall", 12), ("island", 6), ("table", 4)] {
        let events = &v.report["cycles"][label]["events"];
        let initial = &events[0]["state"];
        assert_eq!(initial["capacity"], limit);
        assert!(initial["stacks"].as_array().unwrap().len() >= 2);
        let empty = events
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == format!("{label}-empty"))
            .unwrap();
        assert_eq!(empty["state"]["stacks"], json!([]));
        assert_eq!(
            v.saves[&format!("{label}-stocked")],
            v.saves[&format!("{label}-restored")]
        );
    }
}

#[test]
fn upper_and_compact_keep_their_own_cases_and_offer_finite_mixed_merchandise_at_grade() {
    for (seed, program) in [
        (42, PotteryProgram::UpperWet),
        (191, PotteryProgram::Compact),
    ] {
        let (mut w, shop) = enter(seed, 64, program);
        assert!(shop.fitted_sales_displays);
        assert!(shop.entrance_tables.is_empty());
        let floor = w.active_interior().unwrap().floor(0).unwrap().clone();
        let stock = w.active_stock();
        for &slot in &shop.wares {
            let actual = stock.iter().find(|b| b.at == grade(slot)).unwrap();
            let (limit, items) = pottery_display_recipe(seed, &shop, slot).unwrap();
            assert_eq!(actual.display_capacity, Some(limit));
            assert_eq!(actual.stacks, items);
        }
        let slot = shop
            .wares
            .iter()
            .copied()
            .find(|s| {
                stock
                    .iter()
                    .any(|b| b.at == grade(*s) && b.stacks.len() >= 2)
            })
            .unwrap();
        pottery_visit::walk(&mut w, &floor, PotteryShop::working_side(slot)).unwrap();
        let before = w.to_json().unwrap();
        let item = bin(&w, grade(slot)).stacks[0].item;
        assert!(w.take_item(grade(slot), item));
        let mut cold = Sandbox::from_json(&w.to_json().unwrap()).unwrap();
        assert!(cold.put_item(grade(slot), item));
        assert_eq!(cold.to_json().unwrap(), before);
    }
}

#[test]
fn archived_v63_street_save_and_ten_merchandise_cases_remain_exact() {
    let (w, shop) = enter(42, 63, PotteryProgram::Production);
    assert!(!shop.fitted_sales_displays);
    assert!(shop.entrance_tables.is_empty());
    let saved = w.to_json().unwrap();
    assert!(!saved.contains("\"stock\""));
    let digest = saved.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    });
    assert_eq!(digest, 0x30aa65cff4e3bb6f);
    assert_eq!(
        Sandbox::from_json(&saved).unwrap().to_json().unwrap(),
        saved
    );
    let bins = w.active_stock();
    let quantities: Vec<u16> = shop
        .wares
        .iter()
        .map(|&s| {
            assert!(pottery_display_recipe(42, &shop, s).is_none());
            let b = bins.iter().find(|b| b.at == grade(s)).unwrap();
            assert_eq!(b.display_capacity, None);
            b.stacks.iter().map(|s| s.quantity).sum()
        })
        .collect();
    assert_eq!(quantities, [0, 2, 3, 1, 2, 3, 0, 2, 1, 0]);
}
