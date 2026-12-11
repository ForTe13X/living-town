#[allow(unused_imports)]
use crate::common::venue_walk;

use sandbox_world::{
    Sandbox, WORLD_TICK,
    stock::{ItemKind, Process},
};
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, BinaryHeap},
};
use worldgen::{
    Feature, Point,
    regional::{MACHINE_SHOP_REGION_GENERATOR_VERSION, MachineShopFreight, RegionalWorld},
    storeys::StoreyPosition,
};

fn at(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn contact(region: &RegionalWorld, building: Point, fixture: Point) -> Point {
    let plan = region
        .buildings_in_chunk(building.chunk())
        .into_iter()
        .find(|plan| plan.id == building)
        .unwrap();
    let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    let slot = floor
        .props
        .iter()
        .find(|slot| slot.point == fixture)
        .unwrap();
    venue_walk::adjacent(fixture)[slot.facing as usize]
}

fn range(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn walk(world: &mut Sandbox, target: Point) {
    let start = world.player();
    let distance = range(start, target);
    let mut parent = BTreeMap::from([(start, (0, start))]);
    let mut pending = BinaryHeap::from([Reverse((distance, 0, start))]);
    while let Some(Reverse((_, cost, point))) = pending.pop() {
        if cost != parent[&point].0 {
            continue;
        }
        if point == target {
            let mut route = Vec::new();
            let mut step = target;
            while step != start {
                route.push(step);
                step = parent[&step].1;
            }
            route.reverse();
            venue_walk::follow(world, &route);
            assert_eq!(world.player(), target);
            return;
        }
        for next in venue_walk::adjacent(point) {
            if range(start, next) + range(next, target) > distance + 56 {
                continue;
            }
            let step_cost = if world.can_step_between(point, next) {
                1
            } else if world.interaction_feature_between(point, next) == Some(Feature::Door)
                && !world.door_open(next)
                && !world.door_locked_at(at(next))
            {
                10
            } else {
                continue;
            };
            let next_cost = cost + step_cost;
            if parent.get(&next).is_none_or(|&(best, _)| next_cost < best) {
                parent.insert(next, (next_cost, point));
                pending.push(Reverse((next_cost + range(next, target), next_cost, next)));
            }
        }
    }
    panic!("no playable route from {start:?} to {target:?}");
}

fn round_trip(world: &Sandbox) -> String {
    let saved = world.to_json().unwrap();
    assert_eq!(
        world.restore_json(&saved).unwrap().to_json().unwrap(),
        saved
    );
    saved
}

fn stock_units(world: &Sandbox, fixture: Point, item: ItemKind) -> u16 {
    world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == at(fixture))
        .expect("reachable working rack")
        .stacks
        .into_iter()
        .find(|stack| stack.item == item)
        .map_or(0, |stack| stack.quantity)
}

fn find_link() -> (RegionalWorld, MachineShopFreight) {
    [731, 42, 83557]
        .into_iter()
        .find_map(|seed| {
            let region = RegionalWorld::with_version(seed, MACHINE_SHOP_REGION_GENERATOR_VERSION)?;
            let link = region
                .machine_shop_freights()
                .min_by_key(|link| (link.route_metres, link.shop))?
                .clone();
            Some((region, link))
        })
        .expect("ordinary generated supplier and machine shop")
}

#[test]
fn finite_steel_runs_through_real_machinists_to_a_restockable_parts_shelf() {
    let (region, link) = find_link();
    let raw_stand = contact(&region, link.warehouse, link.raw_stock);
    let finished_stand = contact(&region, link.warehouse, link.finished_stock);
    let site = region.industrial_site_at(link.shop).unwrap();
    let [dx, dy] = site.forward;
    let shop_stand = Point::new(link.shop.x + dx, link.shop.y + dy);
    let mut world = Sandbox::from_region_at(region, raw_stand).unwrap();
    let read = |world: &Sandbox| world.machine_shop_stock(link.shop).unwrap();
    assert_eq!(stock_units(&world, link.raw_stock, ItemKind::SteelStock), 8);
    assert_eq!(read(&world).in_transit, None);
    assert!(world.take_item(at(link.raw_stock), ItemKind::SteelStock));
    walk(&mut world, finished_stand);
    assert_eq!(
        stock_units(&world, link.finished_stock, ItemKind::BearingSleeve),
        0
    );
    assert!(!world.put_item(at(link.finished_stock), ItemKind::SteelStock));
    walk(&mut world, raw_stand);
    assert!(world.put_item(at(link.raw_stock), ItemKind::SteelStock));

    world.advance_time(WORLD_TICK);
    let ordered = read(&world);
    let inbound = ordered.in_transit.unwrap();
    assert_eq!(ordered.warehouse_steel, 6);
    assert_eq!(ordered.shop_steel, 0);
    assert_eq!(inbound.item, ItemKind::SteelStock);
    assert_eq!(
        (inbound.origin, inbound.rack),
        (link.warehouse, at(link.raw_stock))
    );
    assert_eq!(
        (inbound.customer, inbound.receiver),
        (link.shop, at(link.receiving))
    );
    assert_eq!(
        inbound.due - inbound.departed,
        16 + u64::from(link.route_metres).div_ceil(8)
    );

    let order_save = round_trip(&world);
    let mut forged: Value = serde_json::from_str(&order_save).unwrap();
    forged["stock"]["machine_shops"][0]["in_transit"]["receiver"] = json!(at(link.dispatch));
    assert!(world.restore_json(&forged.to_string()).is_err());

    walk(&mut world, link.road[0]);
    assert!(world.active_building_plan().is_none());
    let mut stepped = world.restore_json(&round_trip(&world)).unwrap();
    let transit = u32::try_from(inbound.due - world.inhabitant_tick()).unwrap();
    world.advance_time(WORLD_TICK * transit);
    for _ in 0..transit {
        stepped.advance_time(WORLD_TICK);
    }
    assert_eq!(world.to_json().unwrap(), stepped.to_json().unwrap());
    assert_eq!(read(&world).shop_steel, 2);

    walk(&mut world, shop_stand);
    assert_eq!(world.active_building_plan().unwrap().id, link.shop);
    assert!(!world.door_open(site.stockroom_door));

    let mut parcels = BTreeSet::new();
    let mut partial_verified = false;
    let mut outbound_verified = false;
    let mut stock = read(&world);
    for _ in 0..2000 {
        world.advance_time(WORLD_TICK);
        parcels.extend(
            world
                .inhabitants()
                .into_iter()
                .filter_map(|worker| worker.carrying),
        );
        stock = read(&world);
        if !partial_verified && parcels.contains(&ItemKind::SteelBlank) {
            round_trip(&world);
            partial_verified = true;
        }
        if !outbound_verified
            && let Some(load) = stock
                .in_transit
                .as_ref()
                .filter(|load| load.item == ItemKind::BearingSleeve)
        {
            assert_eq!((load.origin, load.rack), (link.shop, at(link.dispatch)));
            assert_eq!(
                (load.customer, load.receiver),
                (link.warehouse, at(link.finished_stock))
            );
            let saved = round_trip(&world);
            assert_eq!(
                Sandbox::from_json(&saved).unwrap().to_json().unwrap(),
                saved
            );
            outbound_verified = true;
        }
        if stock.warehouse_sleeves == 4 && stock.shop_sleeves > 0 && stock.in_transit.is_none() {
            break;
        }
    }
    assert!(
        partial_verified && outbound_verified,
        "{stock:?}\nparcels {parcels:?}\nprocesses {:?}\npeople {:?}\nworkcells {:?}",
        world.production_totals(),
        world.inhabitants(),
        site.machines().collect::<Vec<_>>()
    );
    assert!(
        [
            ItemKind::SteelStock,
            ItemKind::SteelBlank,
            ItemKind::TurnedSleeve,
            ItemKind::BearingSleeve
        ]
        .into_iter()
        .all(|item| parcels.contains(&item)),
        "{parcels:?}"
    );
    assert!(world.door_open(site.stockroom_door));
    assert_eq!(stock.warehouse_sleeves, 4, "{stock:?}");
    assert!(stock.shop_sleeves > 0, "{stock:?}");
    assert!(stock.in_transit.is_none(), "{stock:?}");
    let produced = world.production_totals();
    assert!(produced[&Process::CutSteel] <= 8);
    assert!(produced[&Process::CutSteel] >= produced[&Process::TurnSleeve]);
    assert!(produced[&Process::TurnSleeve] >= produced[&Process::InspectSleeve]);
    assert!(
        world
            .produce_in_transit()
            .iter()
            .all(|load| load.factory != link.shop)
    );

    walk(&mut world, finished_stand);
    assert_eq!(
        stock_units(&world, link.finished_stock, ItemKind::BearingSleeve),
        4
    );
    assert!(world.take_item(at(link.finished_stock), ItemKind::BearingSleeve));
    assert_eq!(
        stock_units(&world, link.finished_stock, ItemKind::BearingSleeve),
        3
    );
    world.advance_time(WORLD_TICK);
    let refill = read(&world).in_transit.unwrap();
    assert_eq!(refill.item, ItemKind::BearingSleeve);
    assert_eq!(refill.quantity, 1);
    assert!(!world.put_item(at(link.finished_stock), ItemKind::BearingSleeve));
    round_trip(&world);
    world.advance_time(WORLD_TICK * u32::try_from(refill.due - world.inhabitant_tick()).unwrap());
    assert_eq!(
        stock_units(&world, link.finished_stock, ItemKind::BearingSleeve),
        4
    );
    assert_eq!(read(&world).sleeves_received, 5);
    assert_eq!(
        world.inventory(),
        vec![sandbox_world::stock::ItemStack {
            item: ItemKind::BearingSleeve,
            quantity: 1
        }]
    );
    round_trip(&world);
}
