use super::*;
use crate::{ActionResult, SaveError, WORLD_TICK};
use worldgen::regional::{
    OILSEED_PRESS_REGION_GENERATOR_VERSION, POSTAL_COLLECTION_REGION_GENERATOR_VERSION,
    RegionalWorld,
};

const SEED: u64 = 42;

fn walk(world: &mut Sandbox, next: Point) {
    let from = world.player();
    if from == next {
        return;
    }
    if !world.can_step_between(from, next) {
        assert_eq!(world.interact(next), ActionResult::DoorOpened);
    }
    assert!(
        world.step(next.x - from.x, next.y - from.y),
        "{from:?} to {next:?}"
    );
}

#[test]
fn batch_and_inbound_load_keep_custody_across_cold_and_warm_restore() {
    let region = RegionalWorld::with_version(SEED, OILSEED_PRESS_REGION_GENERATOR_VERSION).unwrap();
    let fit = region.oilseed_presses()[0].clone();
    let mut world = Sandbox::from_region_at(region, fit.staff_route[0]).unwrap();
    let status = |w: &Sandbox| w.oilseed_status(fit.id).unwrap();
    let mill = |w: &Sandbox| w.feed_mill_stock(fit.mill).unwrap();

    world.advance_time(WORLD_TICK);
    assert_eq!(mill(&world).external_meal_remaining, 0);
    assert_eq!(mill(&world).meal, 0);
    assert_eq!(mill(&world).delivery, None);
    assert_eq!(
        world.operate_oilseed(fit.id, OilseedStation::Press),
        OilseedAction::NotAtStation
    );
    let waiting = world.to_json().unwrap();
    assert_eq!(
        world.restore_json(&waiting).unwrap().to_json().unwrap(),
        waiting
    );

    let path: Vec<_> = fit
        .staff_route
        .iter()
        .chain(&fit.operating_route)
        .copied()
        .collect();
    let press = path
        .iter()
        .position(|&point| point == fit.press.stand)
        .unwrap();
    for &next in &path[..=press] {
        walk(&mut world, next);
    }
    assert_eq!(
        world.nearby_oilseed_station(),
        Some((fit.id, OilseedStation::Press))
    );
    assert_eq!(
        world.operate_oilseed(fit.id, OilseedStation::Meal),
        OilseedAction::NotAtStation
    );
    assert_eq!(
        world.operate_oilseed(fit.id, OilseedStation::Press),
        OilseedAction::Started
    );
    assert_eq!(
        world.operate_oilseed(fit.id, OilseedStation::Press),
        OilseedAction::Running
    );
    let pending = status(&world);
    let batch = pending.batch.unwrap();
    assert_eq!(pending.raw, fit.raw.capacity - RAW_PER_BATCH);
    assert_eq!(
        (pending.meal, pending.oil, pending.batches_completed),
        (0, 0, 0)
    );

    for &next in path[..press].iter().rev() {
        walk(&mut world, next);
    }
    assert!(world.active_building_plan().is_none());
    world.advance_time(WORLD_TICK * 4);
    let partial = world.to_json().unwrap();
    let mut cold = Sandbox::from_json(&partial).unwrap();
    assert_eq!(cold.to_json().unwrap(), partial);
    assert_eq!(status(&cold), pending);

    let mut malformed: serde_json::Value = serde_json::from_str(&partial).unwrap();
    malformed["stock"]["oilseed"][0]["batch"]["due"] = serde_json::json!(batch.due + 1);
    assert!(matches!(
        world.restore_json(&malformed.to_string()),
        Err(SaveError::InvalidStock)
    ));

    let ticks = u32::try_from(batch.due - world.inhabitant_tick()).unwrap();
    world.advance_time(WORLD_TICK * ticks);
    for _ in 0..ticks {
        cold.advance_time(WORLD_TICK);
    }
    let pressed = status(&world);
    assert_eq!(world.to_json().unwrap(), cold.to_json().unwrap());
    assert_eq!(
        (pressed.batch, pressed.batches_completed, pressed.oil),
        (None, 1, 1)
    );
    assert_eq!(pressed.meal + pressed.meal_dispatched, MEAL_PER_BATCH);

    let oil = path
        .iter()
        .position(|&point| point == fit.oil.stand)
        .unwrap();
    for &next in &path[..=oil] {
        walk(&mut world, next);
    }
    assert_eq!(
        world.nearby_oilseed_station(),
        Some((fit.id, OilseedStation::Oil))
    );
    assert_eq!(
        world.operate_oilseed(fit.id, OilseedStation::Oil),
        OilseedAction::OilCollected
    );
    assert_eq!(
        world.operate_oilseed(fit.id, OilseedStation::Oil),
        OilseedAction::OilEmpty
    );
    assert_eq!(
        world.operate_oilseed(fit.id, OilseedStation::Press),
        OilseedAction::NotAtStation
    );
    let unit = world
        .inventory()
        .into_iter()
        .find(|stack| stack.item == ItemKind::CrudeSoyOil)
        .unwrap();
    assert_eq!(unit.quantity, 1);
    assert_eq!(status(&world).oil_collected, 1);
    let packed = world.to_json().unwrap();
    let mut malformed: serde_json::Value = serde_json::from_str(&packed).unwrap();
    malformed["stock"]["oilseed"][0]["oil_collected"] = serde_json::json!(0);
    assert!(matches!(
        world.restore_json(&malformed.to_string()),
        Err(SaveError::InvalidStock)
    ));
    assert_eq!(
        world.restore_json(&packed).unwrap().to_json().unwrap(),
        packed
    );

    let mut steps = 0;
    let first_load = loop {
        if let Some(load) = status(&world).delivery {
            break load;
        }
        assert!(steps < 1200, "the paired mill never sent its meal truck");
        world.advance_time(WORLD_TICK);
        steps += 1;
    };
    assert_eq!(first_load.departed, world.inhabitant_tick());
    assert_eq!(first_load.material, FeedMaterial::SoybeanMeal);
    assert_eq!(first_load.quantity, 2);
    assert_eq!(status(&world).meal, MEAL_PER_BATCH - first_load.quantity);
    assert_eq!(status(&world).meal_dispatched, first_load.quantity);
    assert_eq!(status(&world).truck, Some(fit.dispatch_truck));
    let signed = fit
        .truck_route
        .iter()
        .position(|&tile| tile == fit.dispatch_truck)
        .unwrap();
    let metres = fit.truck_route.len() - 1 - signed + fit.delivery_route.len() - 1;
    assert_eq!(
        first_load.onsite - first_load.departed,
        2 + (metres.div_ceil(2)) as u64
    );
    let inbound = world.to_json().unwrap();
    let mut resumed = world.restore_json(&inbound).unwrap();
    assert_eq!(resumed.to_json().unwrap(), inbound);
    let mut malformed: serde_json::Value = serde_json::from_str(&inbound).unwrap();
    malformed["stock"]["oilseed"][0]["meal_dispatched"] =
        serde_json::json!(first_load.quantity - 1);
    assert!(matches!(
        world.restore_json(&malformed.to_string()),
        Err(SaveError::InvalidStock)
    ));
    let until_unload = u32::try_from(first_load.due - first_load.departed).unwrap();
    world.advance_time(WORLD_TICK * until_unload);
    for _ in 0..until_unload {
        resumed.advance_time(WORLD_TICK);
    }
    assert_eq!(world.to_json().unwrap(), resumed.to_json().unwrap());
    assert!(mill(&world).returning);
    assert_eq!(mill(&world).external_meal_remaining, 0);
    assert_eq!(
        mill(&world).meal + u16::from(mill(&world).batch.is_some()),
        first_load.quantity
    );
    assert_eq!(status(&world).delivery, None);
}

#[test]
fn completed_batches_respect_finite_receiving_and_both_output_spaces() {
    let region = RegionalWorld::with_version(SEED, OILSEED_PRESS_REGION_GENERATOR_VERSION).unwrap();
    let mut fit = region.oilseed_presses()[0].clone();
    fit.raw.capacity = RAW_PER_BATCH * 2;
    fit.meal.capacity = MEAL_PER_BATCH;
    fit.oil.capacity = 1;
    let mut ledger = OilseedLedger::new(fit.id);
    assert_eq!(ledger.start(&fit, 0), OilseedAction::Started);
    assert!(ledger.complete_at(BATCH_TICKS));
    ledger.meal_dispatched = MEAL_PER_BATCH;
    assert_eq!(ledger.start(&fit, BATCH_TICKS), OilseedAction::OutputFull);
    ledger.meal_dispatched = 0;
    ledger.oil_collected = 1;
    assert_eq!(ledger.start(&fit, BATCH_TICKS), OilseedAction::OutputFull);
    ledger.meal_dispatched = MEAL_PER_BATCH;
    assert_eq!(ledger.start(&fit, BATCH_TICKS), OilseedAction::Started);
    assert!(ledger.complete_at(BATCH_TICKS * 2));
    assert_eq!(
        ledger.start(&fit, BATCH_TICKS * 2),
        OilseedAction::ReserveEmpty
    );
    assert_eq!((ledger.raw(&fit), ledger.meal(), ledger.oil()), (0, 3, 1));
    assert!(ledger.valid(&fit, BATCH_TICKS * 2));
}

#[test]
fn archived_mill_save_retains_the_terminal_meal_and_omits_oilseed_ledgers() {
    let region =
        RegionalWorld::with_version(SEED, POSTAL_COLLECTION_REGION_GENERATOR_VERSION).unwrap();
    assert!(region.oilseed_presses().is_empty());
    let mill = region.feed_mills()[0].clone();
    let mut archive = Sandbox::from_region_at(region, mill.staff_route[0]).unwrap();
    assert_eq!(
        archive
            .feed_mill_stock(mill.id)
            .unwrap()
            .external_meal_remaining,
        mill.external_meal_capacity
    );
    archive.advance_time(WORLD_TICK);
    let state = archive.feed_mill_stock(mill.id).unwrap();
    let delivery = state.delivery.unwrap();
    assert_eq!(delivery.material, FeedMaterial::SoybeanMeal);
    assert_eq!(delivery.onsite - delivery.departed, 32);
    assert_eq!(
        state.external_meal_remaining + delivery.quantity,
        mill.external_meal_capacity
    );
    let recorded = archive.to_json().unwrap();
    assert!(!recorded.contains("\"oilseed\""));
    assert_eq!(
        archive.restore_json(&recorded).unwrap().to_json().unwrap(),
        recorded
    );
}
