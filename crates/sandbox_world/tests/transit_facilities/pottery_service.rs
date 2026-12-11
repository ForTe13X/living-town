#[allow(unused_imports)]
use crate::common::indoor_walk;
#[allow(unused_imports)]
use crate::common::pottery_visit;
#[allow(unused_imports)]
use crate::common::venue_walk;
use sandbox_world::{
    Sandbox, WORLD_TICK,
    pottery::{PotteryOperator, PotteryStage},
    stock::ItemKind,
};
use worldgen::{
    regional::{PotteryProgram, PotteryShop, RegionalWorld},
    storeys::StoreyPosition,
};
#[test]
fn finite_grade_batch_pauses_at_a_vacant_wheel_and_survives_the_cold_kiln() {
    let v = pottery_visit::visit(42, PotteryProgram::Production, None).unwrap();
    let mut from_disk = Sandbox::from_json(&v.saves["firing"]).unwrap();
    let mut warm = v.world.restore_json(&v.saves["firing"]).unwrap();
    assert_eq!(from_disk.to_json().unwrap(), v.saves["firing"]);
    for _ in 0..24 {
        from_disk.advance_time(WORLD_TICK);
        warm.advance_time(WORLD_TICK);
        assert_eq!(from_disk.to_json().unwrap(), warm.to_json().unwrap());
    }
    let mut exhausted = v.world.restore_json(&v.saves["on-display"]).unwrap();
    let observer = exhausted.player();
    exhausted.advance_time(WORLD_TICK * 250);
    let ledger = exhausted.pottery_workshop().unwrap();
    assert_eq!((ledger.formed, ledger.fired), (3, 3));
    assert_eq!(
        pottery_visit::units(&exhausted, v.shop.display, 0, ItemKind::StonewareMug),
        3
    );
    let kiln = v.shop.kiln.unwrap()[0];
    let floor = exhausted
        .active_interior()
        .unwrap()
        .floor(0)
        .unwrap()
        .clone();
    for (source, receiver, item) in [
        (v.shop.reserve[2], kiln, ItemKind::Timber),
        (v.shop.reserve[0], v.shop.clay, ItemKind::Clay),
        (v.shop.reserve[1], v.shop.sink, ItemKind::WaterMeasure),
    ] {
        assert_eq!(pottery_visit::units(&exhausted, receiver, 0, item), 0);
        let original = pottery_visit::units(&exhausted, source, 0, item);
        pottery_visit::walk(&mut exhausted, &floor, PotteryShop::working_side(source)).unwrap();
        assert!(exhausted.take_item(
            StoreyPosition {
                point: source.point,
                level: 0
            },
            item
        ));
        assert_eq!(
            pottery_visit::units(&exhausted, source, 0, item),
            original - 1
        );
        pottery_visit::walk(&mut exhausted, &floor, PotteryShop::working_side(receiver)).unwrap();
        assert!(exhausted.put_item(
            StoreyPosition {
                point: receiver.point,
                level: 0
            },
            item
        ));
    }
    pottery_visit::walk(&mut exhausted, &floor, observer).unwrap();
    let partial = exhausted.to_json().unwrap();
    exhausted = exhausted.restore_json(&partial).unwrap();
    assert_eq!(exhausted.to_json().unwrap(), partial);
    exhausted.advance_time(WORLD_TICK * 160);
    assert_eq!(
        pottery_visit::units(&exhausted, v.shop.display, 0, ItemKind::StonewareMug),
        4
    );
    assert_eq!(
        pottery_visit::units(&exhausted, kiln, 0, ItemKind::Igniter),
        1
    );
    let mut carried_tool = v
        .world
        .restore_json(&v.saves["before-player-kiln"])
        .unwrap();
    let loading = StoreyPosition {
        point: kiln.point,
        level: 0,
    };
    let other = v.shop.rack;
    let rack = StoreyPosition {
        point: other.point,
        level: 0,
    };
    assert!(carried_tool.take_item(loading, ItemKind::Igniter));
    assert!(carried_tool.take_item(loading, ItemKind::Timber));
    pottery_visit::walk(&mut carried_tool, &floor, PotteryShop::working_side(other)).unwrap();
    assert!(carried_tool.put_item(rack, ItemKind::Igniter));
    pottery_visit::walk(&mut carried_tool, &floor, PotteryShop::working_side(kiln)).unwrap();
    let unlit = carried_tool.to_json().unwrap();
    assert!(!carried_tool.operate_pottery(loading));
    assert_eq!(carried_tool.to_json().unwrap(), unlit);
    pottery_visit::walk(&mut carried_tool, &floor, PotteryShop::working_side(other)).unwrap();
    assert!(carried_tool.take_item(rack, ItemKind::Igniter));
    pottery_visit::walk(&mut carried_tool, &floor, PotteryShop::working_side(kiln)).unwrap();
    let fuel = pottery_visit::units(&carried_tool, kiln, 0, ItemKind::Timber);
    assert!(carried_tool.operate_pottery(loading));
    assert_eq!(
        pottery_visit::units(&carried_tool, kiln, 0, ItemKind::Timber),
        fuel
    );
    assert!(
        carried_tool
            .inventory()
            .iter()
            .any(|i| i.item == ItemKind::Igniter && i.quantity == 1)
    );
    assert!(
        !carried_tool
            .inventory()
            .iter()
            .any(|i| i.item == ItemKind::Timber)
    );
    let mut bad: serde_json::Value = serde_json::from_str(&v.saves["firing"]).unwrap();
    bad["stock"]["pottery"][0]["fired"] = serde_json::json!(3);
    assert!(v.world.restore_json(&bad.to_string()).is_err());
    let mut w = v.world.restore_json(&v.saves["customer-mug"]).unwrap();
    assert_eq!(
        w.inventory()
            .iter()
            .find(|i| i.item == ItemKind::StonewareMug)
            .unwrap()
            .quantity,
        1
    );
    assert!(w.put_item(
        StoreyPosition {
            point: v.shop.display.point,
            level: 0
        },
        ItemKind::StonewareMug
    ));
}
#[test]
fn upper_wet_shop_racks_each_piece_without_inventing_a_kiln() {
    let v = pottery_visit::visit(42, PotteryProgram::UpperWet, None).unwrap();
    // The street observer reaches these camera squares while the customer and potter
    // are active. Their assigned starts and waiting places exist before the first tick.
    for (name, stop) in [
        ("entrance", "retail-display"),
        ("stair-landing", "wheel-side"),
    ] {
        let arrived = v.world.restore_json(&v.saves[name]).unwrap();
        assert_eq!(arrived.inhabitant_tick(), 0);
        let stands = arrived.pottery_crew_stands();
        assert!(!stands.is_empty());
        let viewer = v.world.restore_json(&v.saves[stop]).unwrap();
        assert!(!stands.contains(&StoreyPosition {
            point: viewer.player(),
            level: viewer.player_level()
        }));
        if stop == "retail-display" {
            let window = PotteryShop::working_side(v.shop.checkout);
            assert!(
                viewer.player().x.abs_diff(window.x) + viewer.player().y.abs_diff(window.y) > 1
            );
        }
    }
    let mut w = v.world.restore_json(&v.saves["racked"]).unwrap();
    assert_eq!(w.player_level(), 1);
    let plan = w.active_building_plan().unwrap();
    let grade = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    let points = v.shop.wares.iter().map(|p| p.point).collect();
    let preview = w.retail_stock_in_view(plan, grade, &points);
    assert_eq!(preview.len(), v.shop.wares.len());
    assert!(preview.iter().any(|bin| !bin.stacks.is_empty()));
    assert!(w.pottery_workshop().unwrap().kiln.is_none());
    w.advance_time(WORLD_TICK * 200);
    assert_eq!(
        pottery_visit::units(&w, v.shop.rack, 1, ItemKind::UnfiredMug),
        3
    );
    assert_eq!(
        pottery_visit::units(&w, v.shop.display, 0, ItemKind::StonewareMug),
        0
    );
    let work = w.pottery_workshop().unwrap();
    assert_eq!((work.formed, work.fired), (3, 0));
    assert!(
        work.wheels
            .iter()
            .all(|w| w.stage == PotteryStage::Idle && w.operator != Some(PotteryOperator::Player))
    );
}
#[test]
fn archived_region_has_no_pottery_and_cold_replays_its_existing_save() {
    let r = worldgen::regional::RegionalWorld::with_version(42, 62).unwrap();
    assert_eq!(r.pottery_shops().count(), 0);
    let start = r.spawn();
    let mut w = Sandbox::from_region_at(r, start).unwrap();
    w.advance_time(WORLD_TICK * 3);
    let saved = w.to_json().unwrap();
    assert!(!saved.contains("pottery"));
    assert!(w.pottery_workshop().is_none());
    assert_eq!(w.pottery_step_surface(), None);
    let mut cold = Sandbox::from_json(&saved).unwrap();
    for _ in 0..24 {
        w.advance_time(WORLD_TICK);
        cold.advance_time(WORLD_TICK);
        assert_eq!(w.to_json().unwrap(), cold.to_json().unwrap());
    }
}

#[test]
fn pottery_floor_contact_follows_the_signed_room_from_street_to_workshop() {
    for (seed, program, work_surface) in [
        (42, PotteryProgram::Production, Some("Ceramic")),
        (42, PotteryProgram::UpperWet, None),
        (191, PotteryProgram::Compact, None),
    ] {
        let region = RegionalWorld::with_version(seed, 63).unwrap();
        let shop = region
            .pottery_shops()
            .find(|s| s.program == program)
            .unwrap()
            .clone();
        let mut world = Sandbox::from_region_at(region, shop.street_to_door[0]).unwrap();
        assert_eq!(world.pottery_step_surface(), None);
        venue_walk::follow(&mut world, &shop.street_to_door[1..]);
        let floors = world.active_interior().unwrap().clone();
        let grade = floors.floor(0).unwrap();
        for (fixture, surface) in [(shop.display, Some("Ceramic")), (shop.reserve[0], None)] {
            pottery_visit::walk(&mut world, grade, PotteryShop::working_side(fixture)).unwrap();
            assert_eq!(
                world.pottery_step_surface(),
                surface,
                "{program:?} {fixture:?}"
            );
        }
        if shop.level == 1 {
            pottery_visit::walk(&mut world, grade, floors.stairs[0].lower.point).unwrap();
            assert!(world.use_stairs(true));
        }
        pottery_visit::walk(
            &mut world,
            floors.floor(shop.level).unwrap(),
            PotteryShop::working_side(shop.wheels[0][0]),
        )
        .unwrap();
        assert_eq!(
            world.pottery_step_surface(),
            work_surface,
            "{program:?} wheel"
        );
    }
}
#[test]
fn compact_shop_reaches_two_distinct_operating_sides_and_the_public_shelf() {
    let v = pottery_visit::visit(191, PotteryProgram::Compact, None).unwrap();
    assert_ne!(
        PotteryShop::working_side(v.shop.wheels[0][0]),
        PotteryShop::working_side(v.shop.kiln.unwrap()[0])
    );
    assert_eq!(
        v.report["events"].as_array().unwrap().last().unwrap()["display"],
        1
    );
}
