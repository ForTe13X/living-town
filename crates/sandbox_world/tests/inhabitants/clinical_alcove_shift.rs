#[allow(unused_imports)]
use crate::common::clinical_supply;
#[allow(unused_imports)]
use crate::common::indoor_walk;
#[allow(unused_imports)]
use crate::common::venue_walk;

use sandbox_world::{Sandbox, WORLD_TICK, stock::ItemKind};
use serde_json::Value;
use worldgen::{Point, PropSlot, regional::RegionalWorld, storeys::StoreyPosition};

fn front(s: PropSlot) -> Point {
    venue_walk::adjacent(s.point)[s.facing as usize]
}
fn at(p: Point, z: i8) -> StoreyPosition {
    StoreyPosition { point: p, level: z }
}
fn walk(w: &mut Sandbox, p: Point) {
    let f = w
        .active_interior()
        .unwrap()
        .floor(w.player_level())
        .unwrap();
    let map = indoor_walk::paths(w, f);
    assert!(
        map.contains_key(&p),
        "no path from {:?} to {p:?}",
        w.player()
    );
    venue_walk::follow(w, &indoor_walk::path_to(&map, p));
}
fn count(w: &Sandbox, p: Point, item: ItemKind) -> u16 {
    w.active_stock()
        .iter()
        .find(|b| b.at.point == p)
        .unwrap()
        .stacks
        .iter()
        .find(|s| s.item == item)
        .map_or(0, |s| s.quantity)
}

#[test]
fn real_campus_round_waits_on_empty_reserve_and_resumes_after_player_returns_stock() {
    let mut v = clinical_supply::visit(42, 1).unwrap();
    clinical_supply::empty_reserve(&mut v).unwrap();
    let w = &mut v.world.restore_json(&v.saves["depleted"]).unwrap();
    let a = &v.clinic;
    let target = at(a.counters[0].point, a.level);
    assert!(v.report["matching_cold_ticks"].as_u64().unwrap() >= 24);
    assert!(
        v.work_route["stops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["clinical_supply"]["phase"] == "carrying")
    );
    assert!(
        v.street_route["stops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "hall-desk")
    );
    let shelf = a
        .waiting
        .as_ref()
        .and_then(|g| g.bookcase)
        .expect("fitted reading shelf");
    let borrowed = v.report["waiting"]["bookcase"]["borrowed"]
        .as_u64()
        .unwrap();
    assert!(borrowed > 0);
    let reading = w.restore_json(&v.saves["reading-shelf-empty"]).unwrap();
    assert_eq!(count(&reading, shelf.point, ItemKind::ReferenceBook), 0);
    assert_eq!(
        u64::from(
            reading
                .inventory()
                .iter()
                .find(|s| s.item == ItemKind::ReferenceBook)
                .unwrap()
                .quantity
        ),
        borrowed
    );
    // The registered shelf has retained its books through the entire empty-reserve wait.
    assert_eq!(
        u64::from(count(w, shelf.point, ItemKind::ReferenceBook)),
        borrowed
    );
    let cartons = w.active_stock();
    for cart in [a.work_cart, a.store_cart] {
        assert!(
            cartons
                .iter()
                .find(|b| b.at.point == cart.point)
                .unwrap()
                .stacks
                .is_empty()
        );
    }
    for slot in [a.chair, a.iv_stand] {
        assert!(cartons.iter().all(|b| b.at.point != slot.point));
    }
    let control = w.player();
    // Return one real unit to a secondary shelf; the empty primary remains empty.
    let backup = a.shelves[3];
    walk(w, front(backup));
    assert!(w.put_item(at(backup.point, a.level), ItemKind::Bandage));
    walk(w, control);
    let mut picked = false;
    for _ in 0..64 {
        w.advance_time(WORLD_TICK);
        let aide = w
            .inhabitants()
            .into_iter()
            .find(|a| a.clinical_counter == Some(target))
            .unwrap();
        if aide.carrying == Some(ItemKind::Bandage) {
            assert_eq!(aide.clinical_source, Some(at(backup.point, a.level)));
            picked = true;
        }
        if aide.deliveries == 1 {
            break;
        }
    }
    assert!(picked);
    assert_eq!(count(w, backup.point, ItemKind::Bandage), 0);
    assert_eq!(count(w, target.point, ItemKind::Bandage), 2);
    let mut corrupt: Value = serde_json::from_str(&v.saves["in-transit"]).unwrap();
    let person = corrupt["life"]["sites"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .flat_map(|s| s["people"].as_array_mut().unwrap())
        .find(|p| p.get("clinical_source").is_some())
        .unwrap();
    person["clinical_source"] = serde_json::json!(a.chair.point);
    assert!(w.restore_json(&corrupt.to_string()).is_err());
}

#[test]
fn player_supplied_counter_returns_the_in_flight_unit_to_its_original_shelf() {
    let v = clinical_supply::visit(170219, 2).unwrap();
    let a = v.clinic;
    // A previously visited public service floor remains live when the visitor walks down.
    let mut downstairs = v.world.restore_json(&v.saves["in-transit"]).unwrap();
    let flight = downstairs
        .active_interior()
        .unwrap()
        .stairs
        .iter()
        .find(|s| s.upper.level == a.level)
        .copied()
        .unwrap();
    walk(&mut downstairs, flight.upper.point);
    assert_eq!(downstairs.stair_destination(false), Some(flight.lower));
    assert!(downstairs.use_stairs(false));
    let mut cold = downstairs
        .restore_json(&downstairs.to_json().unwrap())
        .unwrap();
    for _ in 0..24 {
        downstairs.advance_time(WORLD_TICK);
        cold.advance_time(WORLD_TICK);
        assert_eq!(downstairs.to_json().unwrap(), cold.to_json().unwrap());
    }
    let receiver = downstairs
        .stock_on_floor(a.level)
        .into_iter()
        .find(|b| b.at.point == a.counters[0].point)
        .unwrap();
    assert_eq!(
        receiver
            .stacks
            .iter()
            .find(|s| s.item == ItemKind::Bandage)
            .unwrap()
            .quantity,
        2
    );
    let mut w = v.world.restore_json(&v.saves["in-transit"]).unwrap();
    let counter = at(a.counters[0].point, a.level);
    let helper = a.shelves[1..]
        .iter()
        .find(|s| count(&w, s.point, ItemKind::Bandage) > 0)
        .copied()
        .unwrap_or(a.shelves[0]);
    // An intervening player may use any accessible adjacent side of a stock fixture.
    let f = w.active_interior().unwrap().floor(a.level).unwrap().clone();
    let map = indoor_walk::paths(&w, &f);
    let touch = venue_walk::adjacent(helper.point)
        .into_iter()
        .filter(|p| map.contains_key(p))
        .min_by_key(|p| indoor_walk::path_to(&map, *p).len())
        .unwrap();
    walk(&mut w, touch);
    assert!(w.take_item(at(helper.point, a.level), ItemKind::Bandage));
    let observer = v.report["observer"]["point"].clone();
    let view: Point = serde_json::from_value(observer).unwrap();
    walk(&mut w, front(a.counters[0]));
    assert!(w.put_item(counter, ItemKind::Bandage));
    walk(&mut w, view);
    let before = count(&w, a.shelves[0].point, ItemKind::Bandage);
    let mut replay = w.restore_json(&w.to_json().unwrap()).unwrap();
    for _ in 0..36 {
        w.advance_time(WORLD_TICK);
        replay.advance_time(WORLD_TICK);
        assert_eq!(w.to_json().unwrap(), replay.to_json().unwrap());
        let aide = w
            .inhabitants()
            .into_iter()
            .find(|r| r.clinical_counter == Some(counter))
            .unwrap();
        if aide.carrying.is_none() {
            assert_eq!(aide.deliveries, 0);
            assert_eq!(count(&w, a.shelves[0].point, ItemKind::Bandage), before + 1);
            assert_eq!(count(&w, counter.point, ItemKind::Bandage), 2);
            return;
        }
    }
    panic!("no return of unneeded bandage")
}

#[test]
fn version_sixty_keeps_its_writable_hospital_save_and_ordinary_stock() {
    let region = RegionalWorld::with_version(42, 60).unwrap();
    let campus = &region.medical_campuses()[0];
    assert!(region.clinical_alcoves(campus.entrance).is_empty());
    let start = campus
        .approaches
        .iter()
        .find(|a| a.door == campus.entrance)
        .unwrap()
        .points
        .clone();
    let mut w = Sandbox::from_region_at(region, start[0]).unwrap();
    venue_walk::follow(&mut w, &start[1..]);
    w.advance_time(WORLD_TICK);
    let pre = w.to_json().unwrap();
    assert!(!pre.contains("clinical_source"));
    assert!(w.inhabitants().iter().all(|p| p.clinical_counter.is_none()));
    let mut replay = w.restore_json(&pre).unwrap();
    w.advance_time(WORLD_TICK * 24);
    replay.advance_time(WORLD_TICK * 24);
    assert_eq!(w.to_json().unwrap(), replay.to_json().unwrap());
}
