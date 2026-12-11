use std::collections::{BTreeMap, VecDeque};

use sandbox_world::{
    Sandbox, WORLD_TICK, WorldSource,
    stock::{ItemKind::Apple, MarketPorterPhase},
};
use serde_json::Value;
use worldgen::{
    Point,
    regional::{
        MARKET_PORTER_REGION_GENERATOR_VERSION, MARKET_RECEIVING_REGION_GENERATOR_VERSION,
        MarketReceiving, RegionalWorld,
    },
    storeys::StoreyPosition,
};

fn at(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn advance_to(world: &mut Sandbox, tick: u64) {
    world.advance_time(WORLD_TICK * u32::try_from(tick - world.inhabitant_tick()).unwrap());
    assert_eq!(world.inhabitant_tick(), tick);
}

fn verify_warm(world: &Sandbox) -> String {
    let save = world.to_json().unwrap();
    assert_eq!(world.restore_json(&save).unwrap().to_json().unwrap(), save);
    save
}

fn apples(world: &Sandbox, point: Point) -> u16 {
    world
        .outdoor_stock(point)
        .unwrap()
        .stacks
        .iter()
        .find(|stack| stack.item == Apple)
        .map_or(0, |stack| stack.quantity)
}

fn walk(world: &mut Sandbox, site: &MarketReceiving, target: Point) {
    let WorldSource::Region(region) = world.worldgen() else {
        unreachable!()
    };
    let court = region.market_pavilion(site.court).unwrap().court;
    let start = world.player();
    let mut pending = VecDeque::from([start]);
    let mut previous = BTreeMap::from([(start, start)]);
    while let Some(point) = pending.pop_front() {
        if point == target {
            let mut route = Vec::new();
            let mut cursor = target;
            while cursor != start {
                route.push(cursor);
                cursor = previous[&cursor];
            }
            for next in route.into_iter().rev() {
                let here = world.player();
                assert!(world.step(next.x - here.x, next.y - here.y));
            }
            return;
        }
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let next = Point::new(point.x + dx, point.y + dy);
            if (site.tile(next).is_some() || court.tile(next).is_some())
                && !previous.contains_key(&next)
                && world.can_step_between(point, next)
            {
                previous.insert(next, point);
                pending.push_back(next);
            }
        }
    }
    panic!("No signed market route from {start:?} to {target:?}");
}

fn market_ledger(save: &mut Value, id: Point) -> &mut Value {
    let point = serde_json::to_value(id).unwrap();
    save["stock"]["markets"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|entry| entry["market"] == point)
        .unwrap()
}

#[test]
fn real_orchard_stock_survives_receiving_sort_and_cart_custody() {
    let region =
        RegionalWorld::with_version(42, MARKET_RECEIVING_REGION_GENERATOR_VERSION).unwrap();
    let site = region
        .market_receivers()
        .first()
        .expect("ordinary receiving annex")
        .clone();
    let stall_list = region.market_pavilion(site.court).unwrap().stalls.clone();
    let mut world = Sandbox::from_region_at(region, site.receiving.stand).unwrap();
    let stocks = |world: &Sandbox| world.market_receiving_stock(site.court).unwrap();
    assert_eq!(world.plot_remaining(site.source), site.source.capacity);
    for route in &site.cart_routes {
        assert_eq!(apples(&world, route.stall), 0);
    }

    world.advance_time(WORLD_TICK);
    let load = stocks(&world)
        .delivery
        .expect("orchard dispatched finite apples");
    assert_eq!(load.plot, site.source);
    let WorldSource::Region(region) = world.worldgen() else {
        unreachable!()
    };
    let removed = region
        .market_receivers()
        .iter()
        .filter(|peer| peer.source == load.plot)
        .filter_map(|peer| world.market_receiving_stock(peer.court)?.delivery)
        .map(|load| load.quantity)
        .sum::<u16>();
    assert_eq!(
        world.plot_remaining(site.source) + removed,
        site.source.capacity
    );
    assert_eq!(apples(&world, site.receiving.point), 0);
    assert_eq!(
        world
            .outdoor_stock(site.receiving.point)
            .unwrap()
            .capacity(),
        site.receiving.capacity - load.quantity
    );
    let en_route = verify_warm(&world);
    let mut forged: Value = serde_json::from_str(&en_route).unwrap();
    market_ledger(&mut forged, site.court)["delivery"]["onsite"] = (load.onsite + 1).into();
    assert!(world.restore_json(&forged.to_string()).is_err());

    advance_to(&mut world, load.onsite);
    assert_eq!(stocks(&world).truck.unwrap().at, site.truck_route[0]);
    assert_eq!(stocks(&world).truck.unwrap().cargo, load.quantity);
    advance_to(&mut world, load.due - 1);
    assert_eq!(stocks(&world).truck.unwrap().at, site.vehicle_bay);
    assert_eq!(apples(&world, site.receiving.point), 0);
    advance_to(&mut world, load.due);
    assert_eq!(stocks(&world).received, u32::from(load.quantity));
    assert_eq!(apples(&world, site.receiving.point), load.quantity);
    assert_eq!(stocks(&world).truck.unwrap().cargo, 0);
    assert!(stocks(&world).truck.unwrap().returning);
    assert!(world.take_item(at(site.receiving.point), Apple));
    let intake = verify_warm(&world);

    advance_to(&mut world, load.due + 2);
    let sorting = stocks(&world)
        .sorting
        .expect("real apples in the sort batch");
    assert_eq!(sorting.quantity, load.quantity - 1);
    assert_eq!(apples(&world, site.receiving.point), 0);
    assert_eq!(apples(&world, site.reserve.point), 0);
    assert_eq!(
        world.outdoor_stock(site.reserve.point).unwrap().capacity(),
        site.reserve.capacity - sorting.quantity
    );
    let sorting_save = verify_warm(&world);
    let mut forged: Value = serde_json::from_str(&sorting_save).unwrap();
    market_ledger(&mut forged, site.court)["sorting"]["quantity"] = (sorting.quantity + 1).into();
    assert!(world.restore_json(&forged.to_string()).is_err());

    advance_to(&mut world, sorting.due);
    let transfer = stocks(&world).transfer.expect("cart took a reserved lot");
    let route = site
        .cart_routes
        .iter()
        .find(|route| route.stall == transfer.stall)
        .unwrap();
    let stall = stall_list
        .iter()
        .find(|stall| stall.point == route.stall)
        .unwrap();
    assert_eq!(stocks(&world).cart.unwrap().at, route.path[0]);
    assert_eq!(stocks(&world).cart.unwrap().cargo, transfer.quantity);
    assert_eq!(stocks(&world).reserve + transfer.quantity, sorting.quantity);
    assert_eq!(apples(&world, stall.point), 0);
    assert!(!world.outdoor_stock(stall.point).unwrap().has_space());
    let carrying = verify_warm(&world);
    assert_eq!(world.market_porter_id(site.court), None);
    assert_eq!(world.market_porter(site.court), None);
    let mut archive: Value = serde_json::from_str(&carrying).unwrap();
    assert!(
        market_ledger(&mut archive, site.court)
            .get("porter")
            .is_none()
    );
    market_ledger(&mut archive, site.court)["porter"] =
        serde_json::json!({"progressed": 0, "waiting": false});
    assert!(world.restore_json(&archive.to_string()).is_err());
    let mut batched = world.restore_json(&intake).unwrap();
    let mut stepped = world.restore_json(&intake).unwrap();
    advance_to(&mut batched, transfer.due + 10);
    while stepped.inhabitant_tick() < transfer.due + 10 {
        stepped.advance_time(WORLD_TICK);
    }
    assert_eq!(batched.to_json().unwrap(), stepped.to_json().unwrap());
    assert_eq!(
        world.restore_json(&carrying).unwrap().to_json().unwrap(),
        carrying
    );

    walk(&mut world, &site, stall.back);
    assert!(!world.take_item(at(stall.point), Apple));
    walk(&mut world, &site, stall.stand);
    assert!(!world.put_item(at(stall.point), Apple));
    advance_to(&mut world, transfer.due);
    assert_eq!(apples(&world, stall.point), transfer.quantity);
    assert!(stocks(&world).cart.unwrap().returning);
    assert_eq!(stocks(&world).cart.unwrap().cargo, 0);
    assert!(world.take_item(at(stall.point), Apple));
    assert!(world.eat_item(Apple));
    assert!(world.put_item(at(stall.point), Apple));
    assert_eq!(apples(&world, stall.point), transfer.quantity);
    assert_eq!(world.meals_eaten(), 1);
    assert!(world.inventory().is_empty());
    let finished = verify_warm(&world);
    let cold = Sandbox::from_json(&finished).unwrap();
    assert_eq!(cold.to_json().unwrap(), finished);
}

#[test]
fn porter_yields_and_keeps_the_signed_lot_reserved_through_reload() {
    let region = RegionalWorld::with_version(42, MARKET_PORTER_REGION_GENERATOR_VERSION).unwrap();
    let site = region.market_receivers().first().unwrap().clone();
    let route = site
        .cart_routes
        .iter()
        .min_by_key(|route| route.stall)
        .unwrap();
    let stall = *region
        .market_pavilion(site.court)
        .unwrap()
        .stalls
        .iter()
        .find(|stall| stall.point == route.stall)
        .unwrap();
    let mut world = Sandbox::from_region_at(region, route.path[1]).unwrap();
    let id = world
        .market_porter_id(site.court)
        .expect("signed receiving shift");
    let stock = |world: &Sandbox| world.market_receiving_stock(site.court).unwrap();
    let porter = |world: &Sandbox| world.market_porter(site.court).unwrap();
    assert!(world.market_porter(site.court).is_none());

    world.advance_time(WORLD_TICK);
    let load = stock(&world)
        .delivery
        .expect("orchard dispatched finite apples");
    advance_to(&mut world, load.due + 2);
    let sorting = stock(&world).sorting.unwrap();
    advance_to(&mut world, sorting.due);
    let transfer = stock(&world).transfer.expect("porter collected real stock");
    let waiting = porter(&world);
    assert_eq!(transfer.stall, route.stall);
    assert_eq!(waiting.id, id);
    assert_eq!(waiting.phase, MarketPorterPhase::Waiting);
    assert_eq!(waiting.walked_metres, 0);
    assert_eq!(waiting.cart.at, route.path[0]);
    assert_eq!(waiting.cart.next, route.path[0]);
    assert_eq!(waiting.cart.cargo, transfer.quantity);
    assert_eq!(Some(waiting.cart), stock(&world).cart);
    assert!(!world.can_step_between(route.path[1], route.path[0]));
    assert_eq!(apples(&world, stall.point), 0);
    assert!(!world.outdoor_stock(stall.point).unwrap().has_space());

    let blocked = verify_warm(&world);
    let cold = Sandbox::from_json(&blocked).unwrap();
    assert_eq!(porter(&cold), waiting);
    assert_eq!(cold.to_json().unwrap(), blocked);
    let mut forged: Value = serde_json::from_str(&blocked).unwrap();
    market_ledger(&mut forged, site.court)["porter"]["progressed"] = 1.into();
    assert!(world.restore_json(&forged.to_string()).is_err());
    let mut stepped = world.restore_json(&blocked).unwrap();
    let delay = 5;
    let delayed = world.inhabitant_tick() + delay;
    advance_to(&mut world, delayed);
    for _ in 0..delay {
        stepped.advance_time(WORLD_TICK);
    }
    assert_eq!(world.to_json().unwrap(), stepped.to_json().unwrap());
    assert_eq!(porter(&world), waiting);
    assert_eq!(stock(&world).transfer.unwrap().due, transfer.due + delay);
    assert_eq!(apples(&world, stall.point), 0);
    assert!(!world.outdoor_stock(stall.point).unwrap().has_space());

    walk(&mut world, &site, stall.stand);
    assert!(!route.path.contains(&world.player()));
    assert_eq!(porter(&world), waiting);
    world.advance_time(WORLD_TICK);
    let moving = porter(&world);
    assert_eq!(moving.id, id);
    assert_eq!(moving.phase, MarketPorterPhase::Hauling);
    assert_eq!(moving.cart.at, route.path[0]);
    assert_eq!(moving.cart.next, route.path[1]);
    assert!(!world.can_step_between(route.path[2], route.path[1]));
    let due = stock(&world).transfer.unwrap().due;
    advance_to(&mut world, due - 1);
    let handoff = porter(&world);
    assert_eq!(handoff.phase, MarketPorterPhase::Handoff);
    assert_eq!(handoff.cart.at, *route.path.last().unwrap());
    assert_eq!(handoff.cart.at, handoff.cart.next);
    assert_eq!(handoff.cart.cargo, transfer.quantity);
    assert_eq!(apples(&world, stall.point), 0);
    verify_warm(&world);

    advance_to(&mut world, due);
    let empty = porter(&world);
    assert_eq!(empty.phase, MarketPorterPhase::Returning);
    assert_eq!(empty.cart.at, handoff.cart.at);
    assert_eq!(empty.walked_metres, handoff.walked_metres);
    assert_eq!(empty.cart.cargo, 0);
    assert_eq!(apples(&world, stall.point), transfer.quantity);
    assert!(!world.outdoor_stock(stall.point).unwrap().has_space());
    advance_to(&mut world, due + (route.path.len() - 1) as u64);
    assert_eq!(apples(&world, stall.point), transfer.quantity);
    assert_eq!(world.market_porter_id(site.court), Some(id));
    verify_warm(&world);
}
