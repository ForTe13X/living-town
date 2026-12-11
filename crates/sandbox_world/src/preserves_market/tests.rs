use super::*;
use crate::{
    SaveError, WORLD_TICK,
    corrugated::{CorrugatedAction, CorrugatedStation},
    stock::Process,
};
use worldgen::regional::PRESERVES_MARKET_REGION_GENERATOR_VERSION;

fn place(world: &mut Sandbox, point: Point) {
    assert!(!world.preserves_market_blocks_ground(point));
    assert!(world.restore_position(at(point)));
}

fn elapse(world: &mut Sandbox, ticks: u64) {
    world.advance_time(WORLD_TICK * u32::try_from(ticks).unwrap());
}

fn rack(world: &Sandbox, point: Point, item: ItemKind) -> u16 {
    world
        .stock_on_floor(0)
        .into_iter()
        .find(|bin| bin.at.point == point)
        .and_then(|bin| bin.stacks.into_iter().find(|stack| stack.item == item))
        .map_or(0, |stack| stack.quantity)
}

fn run_factory(world: &mut Sandbox, site: &PreservesMarket) {
    let plant = world.corrugated_link(site.converter).unwrap().clone();
    assert_eq!(
        world.operate_corrugated(site.converter, CorrugatedStation::Line),
        CorrugatedAction::Started
    );
    let cycle = world
        .corrugated_status(site.converter)
        .unwrap()
        .cycle
        .unwrap();
    elapse(world, cycle.due - cycle.started);
    let box_load = world
        .corrugated_status(site.converter)
        .unwrap()
        .shipment
        .unwrap();
    place(world, plant.truck_route[0]);
    elapse(world, box_load.due - box_load.departed);
    place(world, plant.receiver.stand);
    assert_eq!(
        world.operate_corrugated(site.converter, CorrugatedStation::Receiver),
        CorrugatedAction::PickedUp
    );
    let order = loop {
        if let Some(order) = world
            .produce_in_transit()
            .iter()
            .find(|load| load.factory == site.factory)
        {
            break *order;
        }
        assert!(world.inhabitant_tick() < box_load.due + 30);
        elapse(world, 1);
    };
    place(world, plant.truck_route[0]);
    let clock = world.inhabitant_tick();
    elapse(world, order.due - clock);
    assert!(world.produce_received().contains(&order));
    place(world, plant.receiver.stand);
    let shift = world.inhabitant_tick();
    while rack(world, plant.preserves, ItemKind::Preserves) < 2
        || world.resident_at(at(plant.packing.stand))
    {
        assert!(
            world.inhabitant_tick() < shift + 500,
            "normal factory production {:?}",
            world.production_totals()
        );
        elapse(world, 1);
    }
    assert!(
        world
            .production_totals()
            .get(&Process::Fill)
            .copied()
            .unwrap_or_default()
            >= 2
    );
    place(world, plant.packing.stand);
    assert_eq!(
        world.operate_corrugated(site.converter, CorrugatedStation::Packing),
        CorrugatedAction::Packed
    );
}

fn round_trip(world: &Sandbox, id: Point) -> Sandbox {
    let save = world.to_json().unwrap();
    let warm = world.restore_json(&save).unwrap();
    assert!(warm.to_json().unwrap() == save);
    let restored = Sandbox::from_json(&save).unwrap();
    assert!(
        restored.to_json().unwrap() == save,
        "snapshot changed at tick {}",
        world.inhabitant_tick()
    );
    assert_eq!(
        world.preserves_market_status(id),
        restored.preserves_market_status(id)
    );
    restored
}

#[test]
fn normal_factory_case_reaches_public_stock_and_survives_save_boundaries() {
    let (region, site) = [42, 81]
        .into_iter()
        .find_map(|seed| {
            let region =
                RegionalWorld::with_version(seed, PRESERVES_MARKET_REGION_GENERATOR_VERSION)?;
            let site = region.preserves_markets().next()?.clone();
            Some((region, site))
        })
        .expect("ordinary corridor with factory and fitted grocer");
    let id = site.converter;
    let start = region.corrugated_link(id).unwrap().line.stand;
    let mut world = Sandbox::from_region_at(region, start).unwrap();
    run_factory(&mut world, &site);
    assert_eq!(world.preserves_market_status(id).unwrap().on_pallet, 1);
    place(&mut world, site.dispatch);
    assert_eq!(
        world.operate_preserves_market(id, PreservesMarketStation::Dispatch),
        PreservesMarketAction::Dispatched
    );
    assert_eq!(
        world.operate_preserves_market(id, PreservesMarketStation::Dispatch),
        PreservesMarketAction::CarrierBusy
    );
    let dispatched = world.preserves_market_status(id).unwrap();
    assert_eq!(
        (
            dispatched.packed_cases,
            dispatched.on_pallet,
            dispatched.outbound_cases
        ),
        (1, 0, 1)
    );
    let mut world = round_trip(&world, id);

    // Visit the real shop while the factory truck runs the independently
    // signed road, service court, and dry receiving route.
    let door = site.public[0];
    let inside = site.public[1];
    let frontage = Point::new(2 * door.x - inside.x, 2 * door.y - inside.y);
    place(&mut world, frontage);
    elapse(&mut world, (site.road.len().saturating_sub(24) / 8) as u64);
    let mut phases = Vec::new();
    let maximum = world.inhabitant_tick() + site.road.len() as u64 + 300;
    while world.preserves_market_status(id).unwrap().received_cases == 0 {
        let status = world.preserves_market_status(id).unwrap();
        let carrier = status.carrier.unwrap();
        assert!(
            !world.preserves_uses_grocery_bay(site.grocer)
                || world.compound_grocery_van(site.grocer).is_none()
        );
        if phases.last() != Some(&carrier.phase) {
            phases.push(carrier.phase);
        }
        assert!(
            world.inhabitant_tick() < maximum,
            "delivery stalled: {status:?}"
        );
        elapse(&mut world, 1);
    }
    assert!(phases.contains(&PreservesMarketPhase::Outbound));
    assert!(phases.contains(&PreservesMarketPhase::Reversing));
    assert!(phases.contains(&PreservesMarketPhase::Unloading));
    while world.preserves_market_blocks_ground(site.receiver.stand) {
        assert!(world.inhabitant_tick() < maximum);
        elapse(&mut world, 1);
    }
    place(&mut world, site.receiver.stand);
    assert_eq!(
        world.operate_preserves_market(id, PreservesMarketStation::Receiver),
        PreservesMarketAction::PickedUp
    );
    assert_eq!(
        world.carried_preserves_market(),
        Some((id, PreservesMarketHeld::SealedCase))
    );
    let mut world = round_trip(&world, id);
    assert_eq!(
        world.operate_preserves_market(id, PreservesMarketStation::Receiver),
        PreservesMarketAction::Unpacked
    );
    assert_eq!(
        world.operate_preserves_market(id, PreservesMarketStation::Receiver),
        PreservesMarketAction::HandsFull
    );
    assert_eq!(
        world.carried_preserves_market(),
        Some((id, PreservesMarketHeld::JarTray))
    );
    let mut world = round_trip(&world, id);
    place(&mut world, site.sales.stand);
    assert_eq!(rack(&world, site.sales.point, ItemKind::Preserves), 0);
    assert_eq!(
        world.operate_preserves_market(id, PreservesMarketStation::Sales),
        PreservesMarketAction::Stocked
    );
    assert!(world.carried_preserves_market().is_none());
    let stocked = world.preserves_market_status(id).unwrap();
    assert_eq!(
        (
            stocked.received_cases,
            stocked.opened_cases,
            stocked.stocked_cases,
            stocked.shelf_jars
        ),
        (1, 1, 1, 2)
    );
    assert_eq!(
        world.operate_preserves_market(id, PreservesMarketStation::Sales),
        PreservesMarketAction::NeedTray
    );
    assert!(world.take_item(at(site.sales.point), ItemKind::Preserves));
    assert_eq!(rack(&world, site.sales.point, ItemKind::Preserves), 1);
    assert!(
        world
            .inventory()
            .iter()
            .any(|stack| stack.item == ItemKind::Preserves && stack.quantity == 1)
    );
    let mut world = round_trip(&world, id);
    let meals = world.meals_eaten();
    assert!(world.eat_item(ItemKind::Preserves));
    assert_eq!(world.meals_eaten(), meals + 1);
    let eaten = world.to_json().unwrap();
    assert!(world.restore_json(&eaten).unwrap().to_json().unwrap() == eaten);
    let mut forged: serde_json::Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    let carton = forged["stock"]["corrugated"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|entry| entry["converter"] == serde_json::to_value(id).unwrap())
        .unwrap();
    carton["retail"]["stocked"] = serde_json::json!(2);
    assert!(matches!(
        world.restore_json(&forged.to_string()),
        Err(SaveError::InvalidStock)
    ));
}
