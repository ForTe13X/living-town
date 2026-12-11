#[allow(unused_imports)]
use crate::common::venue_walk;

use std::collections::{BTreeMap, VecDeque, btree_map::Entry};

use sandbox_world::{
    Sandbox, WORLD_TICK,
    stock::{
        CompoundGroceryStock, CompoundGroceryTransferKind, GroceryDeliveryPhase,
        GroceryHandlingPhase, ItemKind,
    },
};
use serde_json::{Value, json};
use worldgen::{
    Point,
    regional::{
        COMPOUND_GROCERY_REGION_GENERATOR_VERSION, CompoundGrocery, CompoundGroceryDelivery,
        GROCERY_DELIVERY_REGION_GENERATOR_VERSION, GROCERY_HANDLING_REGION_GENERATOR_VERSION,
        GROCERY_SERVICE_COURT_REGION_GENERATOR_VERSION, GroceryDeliveryKind,
        MARKET_PORTER_REGION_GENERATOR_VERSION, PrimaryPlot, RegionalWorld,
    },
    storeys::{FloorPlan, StoreyPosition},
};

fn at(point: Point) -> StoreyPosition {
    StoreyPosition { level: 0, point }
}

fn advance(world: &mut Sandbox, to: u64) {
    world.advance_time(WORLD_TICK * u32::try_from(to - world.inhabitant_tick()).unwrap());
    assert_eq!(world.inhabitant_tick(), to);
}

fn save(world: &Sandbox) -> String {
    let save = world.to_json().unwrap();
    assert_eq!(world.restore_json(&save).unwrap().to_json().unwrap(), save);
    save
}

fn find_grocery(region: &RegionalWorld) -> (Point, CompoundGrocery) {
    region
        .highstreet_compounds()
        .chain(region.tract_compounds())
        .find_map(|site| {
            let shop = site.produce.entrance;
            let building = region
                .buildings_in_chunk(shop.chunk())
                .into_iter()
                .find(|b| b.id == shop)?;
            Some((
                shop,
                region
                    .compound_grocery(&building, building.resolved_storeys.as_ref()?.floor(0)?)?,
            ))
        })
        .expect("ordinary compound grocery")
}

fn walk_when_clear(world: &mut Sandbox, floor: &FloorPlan, target: Point, wait: u64) {
    let deadline = world.inhabitant_tick() + wait;
    loop {
        if venue_walk::route(world, floor, target).is_some() {
            venue_walk::walk(world, floor, target);
            return;
        }
        assert!(
            world.inhabitant_tick() < deadline,
            "staff blocked {target:?}"
        );
        world.advance_time(WORLD_TICK);
    }
}

fn assert_fixture_stock(world: &Sandbox, fixture: Point, quantity: u16) {
    let bin = world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == at(fixture))
        .expect("fixture accessible from fitted stand");
    assert_eq!(
        bin.stacks
            .iter()
            .find(|s| s.item == ItemKind::Apple)
            .map_or(0, |s| s.quantity),
        quantity
    );
}

fn assert_custody(world: &Sandbox, stock: CompoundGroceryStock) {
    let carried = world
        .inventory()
        .into_iter()
        .find(|stack| stack.item == ItemKind::Apple)
        .map_or(0, |stack| stack.quantity);
    let held = stock.transfer.map_or(0, |batch| batch.quantity);
    assert_eq!(
        u32::from(stock.receiving + stock.reserve + stock.sales + held + carried),
        stock.received
    );
}

fn entries(values: &Value) -> impl Iterator<Item = &Value> {
    values.as_array().into_iter().flatten()
}

fn assert_orchard_manifest(world: &Sandbox, plot: PrimaryPlot) {
    let save: Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    let plot_json = json!(plot);
    let stock = &save["stock"];
    let dispatches = entries(&stock["incoming"])
        .chain(entries(&stock["produce_received"]))
        .chain(entries(&stock["markets"]).flat_map(|site| {
            site.get("delivery")
                .into_iter()
                .chain(entries(&site["receipts"]))
        }))
        .chain(entries(&stock["groceries"]).flat_map(|site| {
            site.get("incoming")
                .into_iter()
                .chain(entries(&site["receipts"]))
        }));
    let total: u64 = dispatches
        .filter(|load| load["plot"] == plot_json)
        .map(|load| load["quantity"].as_u64().unwrap())
        .sum();
    let harvest = entries(&stock["harvests"])
        .find(|harvest| harvest["plot"] == plot_json)
        .unwrap();
    assert_eq!(harvest["shipped"], total);
    assert_eq!(
        u64::from(world.plot_remaining(plot)) + total,
        u64::from(plot.capacity)
    );
}

#[test]
fn compound_apples_follow_the_same_finite_lot_through_the_shop() {
    let region =
        RegionalWorld::with_version(42, COMPOUND_GROCERY_REGION_GENERATOR_VERSION).unwrap();
    let (shop, plan) = find_grocery(&region);
    let building = region
        .buildings_in_chunk(shop.chunk())
        .into_iter()
        .find(|b| b.id == shop)
        .unwrap();
    let floor = building
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    let mut world = Sandbox::from_region_at(region, plan.receiving_route[0]).unwrap();
    let read = |w: &Sandbox| w.compound_grocery_stock(shop).unwrap();
    assert_eq!(read(&world).received, 0);
    assert_eq!(read(&world).sales, 0);
    advance(&mut world, 1);
    let load = read(&world)
        .incoming
        .expect("the apron activates real orchard orders");
    assert!(load.quantity > 0);
    assert_orchard_manifest(&world, load.plot);
    let dispatched = save(&world);
    let mut stepped = world.restore_json(&dispatched).unwrap();
    advance(&mut world, load.due);
    assert_eq!(read(&world).receiving, load.quantity);
    assert_eq!(read(&world).reserve, 0);
    assert_eq!(read(&world).sales, 0);
    assert_custody(&world, read(&world));
    assert_orchard_manifest(&world, load.plot);
    for _ in 1..load.due {
        stepped.advance_time(WORLD_TICK);
    }
    assert_eq!(world.to_json().unwrap(), stepped.to_json().unwrap());
    venue_walk::follow(&mut world, &plan.receiving_route[1..]);
    assert_fixture_stock(&world, plan.receiving.point, load.quantity);

    advance(&mut world, load.due + 4);
    let staging = read(&world).transfer.unwrap();
    assert_eq!(staging.kind, CompoundGroceryTransferKind::ToReserve);
    assert_eq!(staging.quantity, load.quantity);
    assert_eq!(read(&world).receiving, 0);
    assert_custody(&world, read(&world));
    let carrying = save(&world);
    assert_eq!(world.compound_grocery_handler_id(shop), None);
    assert_eq!(world.compound_grocery_handler(shop), None);
    let mut archive: Value = serde_json::from_str(&carrying).unwrap();
    let grocer = &mut archive["stock"]["groceries"][0];
    assert!(grocer.get("handler").is_none());
    grocer["handler"] = json!({"elapsed": 0, "waiting": false});
    assert!(world.restore_json(&archive.to_string()).is_err());
    let cold = Sandbox::from_json(&carrying).unwrap();
    assert_eq!(read(&cold), read(&world));
    assert_eq!(cold.to_json().unwrap(), carrying);
    let mut forged: Value = serde_json::from_str(&carrying).unwrap();
    forged["stock"]["groceries"][0]["stations"]["sales"] = json!(plan.receiving.point);
    assert!(world.restore_json(&forged.to_string()).is_err());

    advance(&mut world, staging.due);
    walk_when_clear(&mut world, floor, plan.reserve.stand, 3);
    assert_eq!(read(&world).reserve, staging.quantity);
    assert_fixture_stock(&world, plan.reserve.point, staging.quantity);
    assert_custody(&world, read(&world));

    advance(&mut world, staging.due + 4);
    let restock = read(&world).transfer.unwrap();
    assert_eq!(restock.kind, CompoundGroceryTransferKind::ToSales);
    assert_eq!(read(&world).sales, 0);
    assert_custody(&world, read(&world));
    advance(&mut world, restock.due);
    walk_when_clear(&mut world, floor, plan.sales.stand, 16);
    assert_fixture_stock(&world, plan.sales.point, restock.quantity);
    assert!(world.take_item(at(plan.sales.point), ItemKind::Apple));
    assert_eq!(read(&world).sales, restock.quantity - 1);
    assert_custody(&world, read(&world));
    assert_orchard_manifest(&world, load.plot);
    save(&world);

    // The customer and window see the same sale fixture and actual picked stock.
    let visible = world.retail_stock_in_view(&building, floor, &[plan.sales.point].into());
    assert_eq!(visible.len(), 1);
    assert_eq!(
        visible[0]
            .stacks
            .iter()
            .find(|stack| stack.item == ItemKind::Apple)
            .map_or(0, |stack| stack.quantity),
        restock.quantity - 1
    );
}

#[test]
fn carried_apples_yield_to_a_player_on_the_same_signed_grocery_route() {
    let region =
        RegionalWorld::with_version(42, GROCERY_HANDLING_REGION_GENERATOR_VERSION).unwrap();
    let shop = Point::new(31220, 293553);
    let building = region
        .buildings_in_chunk(shop.chunk())
        .into_iter()
        .find(|b| b.id == shop)
        .unwrap();
    let floor = building
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    let plan = region.compound_grocery(&building, floor).unwrap();
    let mut world = Sandbox::from_region_at(region, plan.receiving_route[0]).unwrap();
    let stock = |world: &Sandbox| world.compound_grocery_stock(shop).unwrap();
    let handler = |world: &Sandbox| world.compound_grocery_handler(shop).unwrap();
    let id = world
        .compound_grocery_handler_id(shop)
        .expect("signed handler identity");
    assert!(world.compound_grocery_handler(shop).is_none());
    world.advance_time(WORLD_TICK);
    let load = stock(&world).incoming.unwrap();
    assert_eq!(load.onsite, None);
    assert_eq!(world.compound_grocery_van(shop), None);
    let scheduled = world.to_json().unwrap();
    advance(&mut world, load.due + 3);
    venue_walk::follow(&mut world, &plan.receiving_route[1..]);
    assert_eq!(world.player(), plan.receiving.stand);
    world.advance_time(WORLD_TICK);
    assert_eq!(stock(&world).receiving, load.quantity);
    assert!(stock(&world).transfer.is_none());
    assert_fixture_stock(&world, plan.receiving.point, load.quantity);

    let route = &plan.reserve_route;
    venue_walk::follow(&mut world, &route[1..2]);
    world.advance_time(WORLD_TICK);
    let transfer = stock(&world)
        .transfer
        .expect("released source starts the carry");
    let pickup = handler(&world);
    assert_eq!(pickup.phase, GroceryHandlingPhase::Pickup);
    assert_eq!(pickup.phase_elapsed, 0);
    assert_eq!(pickup.id, id);
    assert_eq!(pickup.at, plan.receiving.stand);
    assert_eq!(pickup.next, pickup.at);
    assert_eq!(pickup.source, plan.receiving.point);
    assert_eq!(pickup.destination, plan.reserve.point);
    assert_eq!(pickup.cargo, transfer.quantity);
    assert_eq!(stock(&world).receiving, 0);
    assert_eq!(stock(&world).reserve, 0);
    assert!(!world.can_step_between(route[1], route[0]));
    assert_custody(&world, stock(&world));
    world.advance_time(WORLD_TICK);
    assert_eq!(handler(&world).phase_elapsed, 1);
    world.advance_time(WORLD_TICK * 2 + WORLD_TICK / 2);
    let waiting = handler(&world);
    assert_eq!(waiting.phase, GroceryHandlingPhase::Waiting);
    assert_eq!(waiting.at, route[0]);
    assert_eq!(waiting.next, waiting.at);
    assert_eq!(waiting.walked_metres, 0);
    assert_eq!(stock(&world).transfer.unwrap().due, transfer.due + 2);
    let held = save(&world);
    let cold = Sandbox::from_json(&held).unwrap();
    assert_eq!(handler(&cold), waiting);
    assert_eq!(cold.to_json().unwrap(), held);
    let mut forged: Value = serde_json::from_str(&held).unwrap();
    forged["stock"]["groceries"][0]["handler"]["waiting"] = false.into();
    assert!(world.restore_json(&forged.to_string()).is_err());

    venue_walk::follow(&mut world, &[plan.rear_door]);
    world.advance_time(WORLD_TICK);
    let moving = handler(&world);
    assert_eq!(moving.phase, GroceryHandlingPhase::Carrying);
    assert_eq!(moving.at, route[0]);
    assert_eq!(moving.next, route[1]);
    assert!(!world.can_step_between(plan.rear_door, route[1]));
    venue_walk::follow(&mut world, &plan.receiving_route[..1]);
    let released = save(&world);
    let mut stepped = world.restore_json(&released).unwrap();
    let due = stock(&world).transfer.unwrap().due;
    advance(&mut world, due - 1);
    while stepped.inhabitant_tick() < due - 1 {
        stepped.advance_time(WORLD_TICK);
    }
    assert_eq!(world.to_json().unwrap(), stepped.to_json().unwrap());
    let handoff = handler(&world);
    assert_eq!(handoff.id, id);
    assert_eq!(handoff.phase, GroceryHandlingPhase::Handoff);
    assert_eq!(handoff.phase_elapsed, 1);
    assert_eq!(handoff.at, plan.reserve.stand);
    assert_eq!(handoff.next, handoff.at);
    assert_eq!(handoff.walked_metres, (route.len() - 1) as u32);
    assert_eq!(stock(&world).reserve, 0);
    assert_custody(&world, stock(&world));
    advance(&mut world, due);
    assert!(world.compound_grocery_handler(shop).is_none());
    assert_eq!(stock(&world).reserve, transfer.quantity);
    assert_custody(&world, stock(&world));
    assert_orchard_manifest(&world, load.plot);
    save(&world);

    // From the apron, a closed stockroom door is handled by the actual
    // signed sales run, with the same cargo and exact destination receipt.
    let mut unattended = world.restore_json(&scheduled).unwrap();
    advance(&mut unattended, load.due + 4);
    let reserve_due = stock(&unattended).transfer.unwrap().due;
    advance(&mut unattended, reserve_due + 4);
    let sales = stock(&unattended).transfer.unwrap();
    assert_eq!(sales.kind, CompoundGroceryTransferKind::ToSales);
    assert!(!unattended.door_open(plan.sales_door));
    let mut visited = Vec::new();
    let mut opened_for_worker = false;
    while let Some(pose) = unattended.compound_grocery_handler(shop) {
        assert!(unattended.inhabitant_tick() <= sales.due);
        assert_eq!(pose.id, id);
        assert_eq!(pose.cargo, sales.quantity);
        assert_eq!(pose.source, plan.reserve.point);
        assert_eq!(pose.destination, plan.sales.point);
        let door_at_next = pose.phase == GroceryHandlingPhase::Waiting
            && venue_walk::adjacent(pose.at).contains(&plan.sales_door);
        if door_at_next {
            assert!(unattended.door_open(plan.sales_door));
            assert_eq!(stock(&unattended).transfer.unwrap().due, sales.due + 1);
            opened_for_worker = true;
            save(&unattended);
        }
        if visited.last() != Some(&pose.at) {
            visited.push(pose.at);
        }
        unattended.advance_time(WORLD_TICK);
    }
    assert!(opened_for_worker);
    assert_eq!(visited, plan.replenishment_route);
    assert_eq!(stock(&unattended).sales, sales.quantity);
    assert_custody(&unattended, stock(&unattended));
}

#[test]
fn admitted_van_keeps_the_lot_until_a_real_dock_handoff() {
    let region =
        RegionalWorld::with_version(42, GROCERY_DELIVERY_REGION_GENERATOR_VERSION).unwrap();
    let (shop, grocery, dock, clear) = region
        .highstreet_compounds()
        .chain(region.tract_compounds())
        .find_map(|site| {
            let shop = site.produce.entrance;
            let building = region
                .buildings_in_chunk(shop.chunk())
                .into_iter()
                .find(|b| b.id == shop)?;
            let grocery = region
                .compound_grocery(&building, building.resolved_storeys.as_ref()?.floor(0)?)?;
            let dock = region.compound_grocery_delivery(&building, &grocery)?;
            let clear = venue_walk::adjacent(dock.unload_stand)
                .into_iter()
                .find(|&point| {
                    !dock.unload_route.contains(&point)
                        && !dock.bay_cells.contains(&point)
                        && region.tile(point).walkable()
                        && !region.ground_detail_blocks_at(point)
                })?;
            (region
                .compound_at(dock.unload_stand)
                .is_some_and(|site| site.produce.entrance == shop)
                && region
                    .nearest_primary_plot(shop, worldgen::regional::PrimaryCrop::Orchard)
                    .is_some_and(|plot| {
                        plot.anchor.x.abs_diff(shop.x) + plot.anchor.y.abs_diff(shop.y) < 35_000
                    }))
            .then_some((shop, grocery, dock, clear))
        })
        .expect("a reachable admitted grocery dock on the ordinary seed");
    let mut world = Sandbox::from_region_at(region, dock.unload_stand).unwrap();
    let stock = |world: &Sandbox| world.compound_grocery_stock(shop).unwrap();
    let van = |world: &Sandbox| world.compound_grocery_van(shop).unwrap();
    advance(&mut world, 1);
    let load = stock(&world).incoming.unwrap();
    let onsite = load.onsite.unwrap();
    assert!(world.compound_grocery_van(shop).is_none());
    assert_orchard_manifest(&world, load.plot);
    advance(&mut world, onsite);
    let approach = van(&world);
    assert_eq!(approach.phase, GroceryDeliveryPhase::Approaching);
    assert_eq!(approach.at, dock.route[0]);
    assert_eq!(approach.next, dock.route[1]);
    assert_eq!(approach.cargo, load.quantity);
    assert_eq!(
        world
            .compound_grocery_vans()
            .find(|(site, _)| *site == shop),
        Some((shop, approach))
    );

    let parked = onsite + dock.bay_index as u64;
    advance(&mut world, parked);
    let waiting = van(&world);
    assert_eq!(waiting.phase, GroceryDeliveryPhase::Waiting);
    assert_eq!(waiting.at, dock.route[dock.bay_index]);
    assert_eq!(waiting.at, waiting.next);
    assert_eq!(waiting.cargo, load.quantity);
    assert!(waiting.unloader.is_none());
    assert_eq!(stock(&world).receiving, 0);
    assert_eq!(stock(&world).received, 0);
    let stopped = save(&world);
    let cold = Sandbox::from_json(&stopped).unwrap();
    assert_eq!(van(&cold), waiting);
    assert_eq!(cold.to_json().unwrap(), stopped);
    let mut forged: Value = serde_json::from_str(&stopped).unwrap();
    let archived_van = &mut forged["stock"]["groceries"][0]["van"];
    assert!(archived_van.get("entry_waiting").is_none());
    assert!(archived_van.get("vehicle_waiting").is_none());
    assert!(archived_van.get("departure_waited").is_none());
    assert!(json!(waiting).get("vehicle_waiting").is_none());
    archived_van["waiting"] = false.into();
    assert!(world.restore_json(&forged.to_string()).is_err());
    advance(&mut world, parked + 4);
    assert_eq!(van(&world), waiting);
    assert_eq!(stock(&world).incoming.unwrap().due, load.due + 5);
    assert_eq!(stock(&world).received, 0);
    assert!(!world.door_open(grocery.rear_door));

    venue_walk::follow(&mut world, &[clear]);
    world.advance_time(WORLD_TICK);
    let pickup = van(&world);
    assert_eq!(pickup.phase, GroceryDeliveryPhase::Unloading);
    assert_eq!(pickup.cargo, 0);
    let worker = pickup.unloader.unwrap();
    assert_eq!(worker.phase, GroceryHandlingPhase::Pickup);
    assert_eq!(worker.at, dock.unload_stand);
    assert_eq!(worker.cargo, load.quantity);
    assert_eq!(worker.destination, grocery.receiving.point);
    assert!(!world.can_step_between(clear, dock.unload_stand));
    let released = save(&world);
    let mut stepped = world.restore_json(&released).unwrap();
    let mut worker_path = vec![worker.at];
    while stock(&stepped).received == 0 {
        assert!(stepped.inhabitant_tick() <= load.due + 6);
        let worker = van(&stepped).unloader.unwrap();
        assert_eq!(worker.cargo, load.quantity);
        if worker_path.last() != Some(&worker.at) {
            worker_path.push(worker.at);
        }
        stepped.advance_time(WORLD_TICK);
    }
    assert_eq!(worker_path, dock.unload_route);
    assert!(stepped.door_open(grocery.rear_door));
    advance(&mut world, stepped.inhabitant_tick());
    assert_eq!(world.to_json().unwrap(), stepped.to_json().unwrap());
    let empty = van(&world);
    assert_eq!(empty.phase, GroceryDeliveryPhase::Departing);
    assert_eq!(empty.cargo, 0);
    assert!(empty.unloader.is_none());
    assert_eq!(empty.at, dock.route[dock.bay_index]);
    assert_eq!(empty.next, dock.route[dock.bay_index + 1]);
    assert_eq!(stock(&world).received, u32::from(load.quantity));
    assert_eq!(stock(&world).receiving, load.quantity);
    assert!(stock(&world).incoming.is_none());
    let filed = save(&world);
    let mut forged: Value = serde_json::from_str(&filed).unwrap();
    forged["stock"]["groceries"][0]
        .as_object_mut()
        .unwrap()
        .remove("van");
    assert!(world.restore_json(&forged.to_string()).is_err());
    let cleared = world.inhabitant_tick() + (dock.route.len() - dock.bay_index - 1) as u64;
    advance(&mut world, cleared);
    assert!(world.compound_grocery_van(shop).is_none());
    assert_eq!(stock(&world).received, u32::from(load.quantity));
    assert_custody(&world, stock(&world));
    assert_orchard_manifest(&world, load.plot);
    save(&world);
}

fn walk_outdoors(world: &mut Sandbox, target: Point) {
    let start = world.player();
    let mut queue = VecDeque::from([start]);
    let mut previous = BTreeMap::from([(start, start)]);
    while let Some(point) = queue.pop_front() {
        if point == target {
            let mut route = Vec::new();
            let mut step = target;
            while step != start {
                route.push(step);
                step = previous[&step];
            }
            route.reverse();
            venue_walk::follow(world, &route);
            return;
        }
        for next in venue_walk::adjacent(point) {
            if next.x.abs_diff(target.x) + next.y.abs_diff(target.y) > 64 {
                continue;
            }
            if let Entry::Vacant(parent) = previous.entry(next)
                && world.can_step_between(point, next)
            {
                parent.insert(point);
                queue.push_back(next);
            }
        }
    }
    panic!("no outdoor foot route from {start:?} to {target:?}");
}

fn crossing_contact(
    world: &Sandbox,
    fit: &CompoundGroceryDelivery,
    indices: std::ops::Range<usize>,
) -> (usize, Point, Point) {
    indices
        .clone()
        .find_map(|index| {
            fit.crossing.iter().copied().find_map(|point| {
                if fit.vehicle_hull_at(index, point)
                    || !fit.vehicle_yield_at(index, point)
                    || indices.start == index && index == fit.bay_index
                    || (indices.start..index).any(|prior| fit.vehicle_yield_at(prior, point))
                {
                    return None;
                }
                let clear = venue_walk::adjacent(point).into_iter().find(|&side| {
                    !fit.crossing.contains(&side)
                        && !fit.unload_route.contains(&side)
                        && !(0..fit.route.len() - 1).any(|other| fit.vehicle_sweep_at(other, side))
                        && world.can_step_between(point, side)
                })?;
                Some((index, point, clear))
            })
        })
        .expect("a shared crossing tile with adjacent clear grade")
}

#[test]
fn service_court_van_yields_at_entry_bay_and_both_crossings() {
    let region =
        RegionalWorld::with_version(42, GROCERY_SERVICE_COURT_REGION_GENERATOR_VERSION).unwrap();
    let (shop, grocery, fit) = region
        .highstreet_compounds()
        .chain(region.tract_compounds())
        .find_map(|compound| {
            let shop = compound.produce.entrance;
            let building = region
                .buildings_in_chunk(shop.chunk())
                .into_iter()
                .find(|b| b.id == shop)?;
            let grocery = region
                .compound_grocery(&building, building.resolved_storeys.as_ref()?.floor(0)?)?;
            let fit = region.compound_grocery_delivery(&building, &grocery)?;
            (fit.kind == GroceryDeliveryKind::ServiceCourt
                && region
                    .nearest_primary_plot(shop, worldgen::regional::PrimaryCrop::Orchard)
                    .is_some_and(|plot| {
                        plot.anchor.x.abs_diff(shop.x) + plot.anchor.y.abs_diff(shop.y) < 35_000
                    }))
            .then_some((shop, grocery, fit))
        })
        .expect("an ordinary seed-42 service court supplied by an orchard");
    let mut world = Sandbox::from_region_at(region, fit.unload_stand).unwrap();
    let stock = |world: &Sandbox| world.compound_grocery_stock(shop).unwrap();
    let van = |world: &Sandbox| world.compound_grocery_van(shop).unwrap();
    let (entry_index, entry, entry_clear) = crossing_contact(&world, &fit, 0..fit.bay_index);
    let (exit_index, exit, exit_clear) =
        crossing_contact(&world, &fit, fit.bay_index..fit.route.len() - 1);
    advance(&mut world, 1);
    let load = stock(&world).incoming.unwrap();
    let onsite = load.onsite.unwrap();
    let road_entry = fit.route[0].point;
    assert!(fit.vehicle_hull_at(0, road_entry));
    walk_outdoors(&mut world, road_entry);
    advance(&mut world, onsite + 2);
    assert!(world.compound_grocery_van(shop).is_none());
    assert_eq!(stock(&world).incoming.unwrap().due, load.due + 3);
    assert_eq!(stock(&world).received, 0);
    let queued = save(&world);
    let queue: Value = serde_json::from_str(&queued).unwrap();
    assert_eq!(queue["stock"]["groceries"][0]["van"]["entry_waiting"], true);
    let mut resumed = Sandbox::from_json(&queued).unwrap();
    walk_outdoors(&mut world, entry);
    walk_outdoors(&mut resumed, entry);
    world.advance_time(WORLD_TICK);
    resumed.advance_time(WORLD_TICK);
    assert_eq!(world.to_json().unwrap(), resumed.to_json().unwrap());
    assert_eq!(van(&world).at, fit.route[0]);
    assert_eq!(van(&world).next, fit.route[1]);
    assert!(!van(&world).vehicle_waiting);
    let visible_entry = world.inhabitant_tick();
    let mut overlap: Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    overlap["player"] = json!(road_entry);
    assert!(world.restore_json(&overlap.to_string()).is_err());

    advance(&mut world, visible_entry + entry_index as u64);
    let inbound = van(&world);
    assert_eq!(inbound.phase, GroceryDeliveryPhase::Approaching);
    assert!(inbound.vehicle_waiting && inbound.unloader.is_none());
    assert_eq!(inbound.at, fit.route[entry_index]);
    assert_eq!(inbound.at, inbound.next);
    assert_eq!(inbound.cargo, load.quantity);
    assert_eq!(stock(&world).received, 0);
    advance(&mut world, visible_entry + entry_index as u64 + 3);
    assert_eq!(van(&world), inbound);
    assert_eq!(stock(&world).incoming.unwrap().due, load.due + 7);
    let held = save(&world);
    let mut forged: Value = serde_json::from_str(&held).unwrap();
    forged["stock"]["groceries"][0]["van"]["vehicle_waiting"] = false.into();
    assert!(world.restore_json(&forged.to_string()).is_err());

    world.advance_time(WORLD_TICK / 2);
    venue_walk::follow(&mut world, &[entry_clear]);
    let released = save(&world);
    let mut resumed = Sandbox::from_json(&released).unwrap();
    resumed.advance_time(WORLD_TICK / 2);
    world.advance_time(WORLD_TICK / 2);
    assert_eq!(world.to_json().unwrap(), resumed.to_json().unwrap());
    let moving = van(&world);
    assert!(!moving.vehicle_waiting);
    assert_eq!(moving.at, inbound.at);
    assert_eq!(moving.next, fit.route[entry_index + 1]);
    assert!(!world.can_step_between(entry_clear, entry));

    let private_contact = fit.route[fit.bay_index].point;
    assert!(!fit.crossing.contains(&private_contact));
    let private_index = (0..fit.bay_index)
        .find(|&index| fit.vehicle_sweep_at(index, private_contact))
        .unwrap();
    assert!(private_index > entry_index);
    assert!(!fit.vehicle_hull_at(private_index, private_contact));
    walk_outdoors(&mut world, private_contact);
    let private_tick = world.inhabitant_tick() + (private_index - entry_index) as u64;
    advance(&mut world, private_tick);
    let private_hold = van(&world);
    assert_eq!(private_hold.at, fit.route[private_index]);
    assert_eq!(private_hold.at, private_hold.next);
    assert!(private_hold.vehicle_waiting);
    assert_eq!(private_hold.cargo, load.quantity);
    save(&world);
    walk_outdoors(&mut world, entry_clear);
    world.advance_time(WORLD_TICK);
    assert!(!van(&world).vehicle_waiting);
    assert_eq!(van(&world).next, fit.route[private_index + 1]);

    let deadline = stock(&world).incoming.unwrap().due + 3;
    let received_tick = loop {
        if stock(&world).received != 0 {
            break world.inhabitant_tick();
        }
        assert!(world.inhabitant_tick() < deadline);
        world.advance_time(WORLD_TICK);
    };
    assert!(world.door_open(grocery.rear_door));
    assert_eq!(stock(&world).receiving, load.quantity);
    assert_eq!(stock(&world).received, u32::from(load.quantity));

    walk_outdoors(&mut world, exit);
    let exit_tick = received_tick + (exit_index - fit.bay_index) as u64;
    advance(&mut world, exit_tick);
    let outbound = van(&world);
    assert_eq!(outbound.phase, GroceryDeliveryPhase::Departing);
    assert!(outbound.vehicle_waiting && outbound.unloader.is_none());
    assert_eq!(outbound.cargo, 0);
    assert_eq!(outbound.at, fit.route[exit_index]);
    assert_eq!(outbound.at, outbound.next);
    advance(&mut world, exit_tick + 3);
    assert_eq!(van(&world), outbound);
    assert_custody(&world, stock(&world));
    let delayed = save(&world);
    let mut forged: Value = serde_json::from_str(&delayed).unwrap();
    let ledger = &mut forged["stock"]["groceries"][0];
    assert_eq!(ledger["receipts"][0]["due"], received_tick);
    assert_eq!(ledger["van"]["departure_waited"], 3);
    ledger["van"]["departure_waited"] = 0.into();
    assert!(world.restore_json(&forged.to_string()).is_err());

    venue_walk::follow(&mut world, &[exit_clear]);
    let snapshot = save(&world);
    let mut resumed = world.restore_json(&snapshot).unwrap();
    world.advance_time(WORLD_TICK);
    resumed.advance_time(WORLD_TICK);
    assert_eq!(world.to_json().unwrap(), resumed.to_json().unwrap());
    let moving = van(&world);
    assert!(!moving.vehicle_waiting);
    assert_eq!(moving.at, outbound.at);
    assert_eq!(moving.next, fit.route[exit_index + 1]);
    assert!(!world.can_step_between(exit_clear, exit));
    let cleared = world.inhabitant_tick() + (fit.route.len() - exit_index - 1) as u64;
    advance(&mut world, cleared);
    assert!(world.compound_grocery_van(shop).is_none());
    assert_eq!(stock(&world).received, u32::from(load.quantity));
    assert_custody(&world, stock(&world));
    assert_orchard_manifest(&world, load.plot);
    save(&world);
}

#[test]
fn legacy_compound_preserves_the_seeded_checkout_stock_and_save_shape() {
    let region = RegionalWorld::with_version(42, MARKET_PORTER_REGION_GENERATOR_VERSION).unwrap();
    let compound = region.highstreet_compounds().next().unwrap().clone();
    let shop = compound.produce;
    let mut world = Sandbox::from_region_at(region, shop.counter_side).unwrap();
    assert_eq!(world.compound_grocery_stock(shop.entrance), None);
    let apples = world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == at(shop.counter))
        .unwrap()
        .stacks
        .into_iter()
        .find(|stack| stack.item == ItemKind::Apple)
        .unwrap();
    assert!(apples.quantity > 0);
    assert!(world.take_item(at(shop.counter), ItemKind::Apple));
    assert!(world.put_item(at(shop.counter), ItemKind::Apple));
    let archived = save(&world);
    assert!(!archived.contains("\"groceries\""));
}
