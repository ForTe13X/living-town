use super::venue_walk::{adjacent, follow, route};
use sandbox_world::{Sandbox, WORLD_TICK, stock::ItemKind};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    Point,
    regional::{RegionalWorld, WorksDistrictKind, WorksTenantKind},
    storeys::FloorPlan,
};

fn go(w: &mut Sandbox, floor: &FloorPlan, p: Point, beside: bool) {
    for _ in 0..100 {
        let targets = if beside {
            adjacent(p).to_vec()
        } else {
            vec![p]
        };
        if let Some(path) = targets
            .into_iter()
            .filter_map(|q| route(w, floor, q))
            .min_by_key(Vec::len)
        {
            follow(w, &path);
            return;
        }
        w.advance_inhabitants();
    }
    panic!(
        "no path from {:?} to {:?} on floor {}",
        w.player(),
        p,
        floor.level
    );
}

/// Find a short, ordinary path around the shoulder from the road.
fn outdoor_path(world: &Sandbox, start: Point, to: Point) -> Option<Vec<Point>> {
    let mut previous = BTreeMap::from([(start, start)]);
    let mut frontier = std::collections::VecDeque::from([start]);
    while let Some(p) = frontier.pop_front() {
        if p == to {
            break;
        }
        for q in adjacent(p) {
            if q.x.abs_diff(start.x) + q.y.abs_diff(start.y) <= 24
                && !previous.contains_key(&q)
                && world.can_step_between(p, q)
            {
                previous.insert(q, p);
                frontier.push_back(q);
            }
        }
    }
    previous.get(&to)?;
    let mut path = vec![];
    let mut p = to;
    while p != start {
        path.push(p);
        p = previous[&p];
    }
    path.reverse();
    Some(path)
}

pub fn sparse_visit(region: RegionalWorld, mut checkpoint: impl FnMut(&str, &Sandbox)) -> Value {
    let district = region
        .works_visit(WorksDistrictKind::DepotEstate)
        .expect("seed has a deep estate");
    let road = district.road;
    let mill = district.mill;
    assert_eq!(district.tenants.len(), 1);
    let address = district.tenants[0].clone();
    let path = &address.public_route;
    let mut w = Sandbox::from_region_at(region, road).unwrap();
    follow(&mut w, &path[1..path.len() / 2]);
    checkpoint("estate-drive", &w);
    follow(&mut w, &path[path.len() / 2..]);
    assert_eq!(w.active_building_plan().unwrap().id, address.tenant.door);
    w.advance_inhabitants();
    let staff = w.inhabitants();
    assert!(!staff.is_empty());
    let floor = address
        .plan()
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    go(&mut w, floor, address.tenant.service_door(), false);
    follow(
        &mut w,
        &address
            .service_route
            .iter()
            .rev()
            .skip(1)
            .copied()
            .collect::<Vec<_>>(),
    );
    assert_eq!(w.player(), road);
    json!({"mill":mill,"road":road,"tenant":address.tenant.kind.label(),"public_steps":path.len()-1,"service_steps":address.service_route.len()-1,"staff":staff.len()})
}

pub fn visit(region: RegionalWorld, mut checkpoint: impl FnMut(&str, &Sandbox)) -> Value {
    let seed = region.seed();
    let district = region
        .works_visit(WorksDistrictKind::ArterialBlock)
        .expect("seed has a working arterial block")
        .clone();
    let mill = region.industrial_site_at(district.mill).unwrap();
    let grade_plan = mill.plan();
    let grade = grade_plan
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    let road = district.road;
    let fence = (-18..=18)
        .flat_map(|x| (-18..=18).map(move |y| Point::new(road.x + x, road.y + y)))
        .filter(|p| region.works_fence_at(*p).is_some())
        .min_by_key(|p| (p.x.abs_diff(road.x) + p.y.abs_diff(road.y), *p));
    let mut world = Sandbox::from_region_at(region, district.road).unwrap();
    checkpoint("arterial", &world);
    if let Some(fence) = fence {
        let path=adjacent(fence).into_iter().filter(|&p| {
            matches!(world.worldgen(),sandbox_world::WorldSource::Region(r) if r.works_surface_at(p)==Some(worldgen::regional::WorksSurface::GravelShoulder))
        }).filter_map(|p|outdoor_path(&world,road,p)).min_by_key(Vec::len).expect("walkable roadside shoulder");
        follow(&mut world, &path);
        assert_eq!(world.works_step_surface(), Some("Gravel"));
        assert!(!world.step(fence.x - world.player().x, fence.y - world.player().y));
        checkpoint("fenced-gate", &world);
        let back = outdoor_path(&world, world.player(), road).unwrap();
        follow(&mut world, &back);
    }
    let mut visited = BTreeSet::new();
    let mut staff = BTreeMap::new();
    for address in &district.tenants {
        let t = address.tenant;
        if !visited.insert(t.kind) {
            continue;
        }
        let tag = match t.kind {
            WorksTenantKind::Office => "office",
            WorksTenantKind::Warehouse => "warehouse",
            WorksTenantKind::Service => "repair",
            WorksTenantKind::Retail => "showroom",
        };
        let floor = address
            .plan()
            .resolved_storeys
            .as_ref()
            .unwrap()
            .floor(0)
            .unwrap();
        let road = &address.public_route;
        let split = road.len().saturating_sub(9).max(1);
        follow(&mut world, &road[1..split]);
        checkpoint(&format!("{tag}-approach"), &world);
        follow(&mut world, &road[split..]);
        assert_eq!(world.active_building_plan().unwrap().id, t.door);
        if t.kind == WorksTenantKind::Retail {
            assert_eq!(world.works_step_surface(), Some("Carpet"));
            go(&mut world, floor, t.point(0, 2), false);
            assert_eq!(world.works_step_surface(), Some("Ceramic"));
        }
        go(&mut world, floor, t.point(0, 4), false);
        world.advance_inhabitants();
        let finish = match t.kind {
            WorksTenantKind::Office => "Ceramic",
            WorksTenantKind::Retail => "Carpet",
            _ => "Concrete",
        };
        assert_eq!(world.works_step_surface(), Some(finish));
        assert!(world.works_inside_fraction().unwrap() > 0.5);
        let people = world.inhabitants();
        assert!(!people.is_empty());
        staff.insert(
            tag,
            people
                .iter()
                .map(|p| json!({"id":p.id,"occupation":p.occupation,"at":p.at}))
                .collect::<Vec<_>>(),
        );
        checkpoint(tag, &world);
        let bin = world
            .active_stock()
            .into_iter()
            .filter(|b| !b.stacks.is_empty())
            .min_by_key(|b| {
                (
                    b.at.point.x.abs_diff(world.player().x)
                        + b.at.point.y.abs_diff(world.player().y),
                    b.at,
                )
            })
            .expect("staffed workplace has fitted stock");
        go(&mut world, floor, bin.at.point, true);
        let item = bin.stacks[0].item;
        assert!(world.take_item(bin.at, item));
        assert!(world.put_item(bin.at, item));
        go(&mut world, floor, t.service_door(), false);
        follow(
            &mut world,
            &address
                .service_route
                .iter()
                .rev()
                .skip(1)
                .copied()
                .collect::<Vec<_>>(),
        );
        assert_eq!(world.player(), district.road);
    }
    // Enter by the receiving lane, physically open the stockroom and wait for an actual timber order.
    let carrier = district
        .tenants
        .iter()
        .find(|a| a.tenant.kind == WorksTenantKind::Warehouse)
        .unwrap_or(&district.tenants[0]);
    let split = carrier
        .service_route
        .iter()
        .position(|p| carrier.mill_delivery_route.contains(p))
        .expect("shared service lane");
    let junction = carrier.service_route[split];
    let join = carrier
        .mill_delivery_route
        .iter()
        .position(|p| *p == junction)
        .unwrap();
    follow(&mut world, &carrier.service_route[1..=split]);
    follow(
        &mut world,
        &carrier.mill_delivery_route[..join]
            .iter()
            .rev()
            .copied()
            .collect::<Vec<_>>(),
    );
    assert_eq!(world.player(), mill.loading_door);
    go(&mut world, grade, mill.stockroom_door, false);
    for _ in 0..24 {
        world.advance_inhabitants();
        if world
            .produce_in_transit()
            .iter()
            .any(|s| s.factory == mill.id)
        {
            break;
        }
    }
    let order = *world
        .produce_in_transit()
        .iter()
        .find(|s| s.factory == mill.id)
        .unwrap();
    go(&mut world, grade, mill.loading_door, false);
    let exit = carrier.mill_delivery_route[1];
    follow(&mut world, &[exit]);
    world.advance_time(
        WORLD_TICK * u32::try_from(order.due.saturating_sub(world.inhabitant_tick())).unwrap(),
    );
    assert!(world.produce_received().contains(&order));
    follow(&mut world, &[mill.loading_door]);
    go(&mut world, grade, mill.stockroom_door, false);
    go(&mut world, grade, mill.loading_door, false);
    let mut waybill = None;
    for _ in 0..1600 {
        world.advance_inhabitants();
        if let Some(s) = world
            .freight_in_transit()
            .iter()
            .find(|s| s.origin == mill.id && s.item == ItemKind::Board)
        {
            waybill = Some(s.clone());
            break;
        }
    }
    let s = waybill.expect("working mill dispatches finished boards");
    let receiver = district
        .tenants
        .iter()
        .find(|a| a.tenant.door == s.customer)
        .expect("mill serves a real local firm");
    let path = &receiver.mill_delivery_route;
    assert_eq!(path[0], world.player());
    assert_eq!(path.last(), Some(&receiver.tenant.service_door()));
    assert_eq!(s.receiver.point, receiver.tenant.receiving_rack());
    follow(&mut world, &path[1..2]);
    let delivered = world
        .freight_delivered()
        .get(&ItemKind::Board)
        .copied()
        .unwrap_or(0);
    let porter = world
        .works_freight_carts()
        .into_iter()
        .find(|c| c.origin == mill.id)
        .unwrap();
    let mut halfway = None;
    for (i, &p) in path.iter().enumerate().skip(1).take(path.len() - 2) {
        if i > 1 {
            follow(&mut world, &[p]);
        }
        let expected = s.departed + 4 + i as u64 * 2;
        world.advance_time(
            WORLD_TICK * u32::try_from(expected.saturating_sub(world.inhabitant_tick())).unwrap(),
        );
        let cart = world
            .works_freight_carts()
            .into_iter()
            .find(|c| c.origin == mill.id && c.departed == s.departed)
            .expect("waybill has a cart on its lane");
        assert_eq!(cart.porter_id, porter.porter_id);
        assert!(cart.walking);
        assert_eq!(cart.position, [p.x as f32, p.y as f32]);
        if i == 4 {
            checkpoint("cart-departure", &world);
        }
        if i == path.len() / 2 {
            checkpoint("in-transit", &world);
            let save = world.to_json().unwrap();
            let mut invalid: Value = serde_json::from_str(&save).unwrap();
            invalid["stock"]["freight"][0]["due"] = json!(s.due - 1);
            assert!(world.restore_json(&invalid.to_string()).is_err());
            let mut invalid: Value = serde_json::from_str(&save).unwrap();
            invalid["stock"]["freight"][0]["receiver"]["point"] =
                json!(receiver.tenant.service_door());
            assert!(world.restore_json(&invalid.to_string()).is_err());
            let mut resumed = Sandbox::from_json(&save).unwrap();
            assert_eq!(resumed.to_json().unwrap(), save);
            let mut same = world.restore_json(&save).unwrap();
            for _ in 0..24 {
                resumed.advance_time(WORLD_TICK / 2);
                same.advance_time(WORLD_TICK / 2);
                assert_eq!(resumed.works_freight_carts(), same.works_freight_carts());
                assert_eq!(resumed.to_json().unwrap(), same.to_json().unwrap());
            }
            halfway = Some((p, world.inhabitant_tick()));
        }
        if i + 5 == path.len() {
            checkpoint("receiving-court", &world);
        }
    }
    // Watch the unloading from outside so the local stock does not move between workers.
    let floor = receiver
        .plan()
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    follow(&mut world, &path[path.len() - 1..]);
    go(&mut world, floor, s.receiver.point, true);
    let count = |w: &Sandbox| {
        w.active_stock()
            .into_iter()
            .find(|b| b.at == s.receiver)
            .unwrap()
            .stacks
            .into_iter()
            .filter(|k| k.item == s.item)
            .map(|k| k.quantity)
            .sum::<u16>()
    };
    let before = count(&world);
    go(&mut world, floor, receiver.tenant.service_door(), false);
    follow(&mut world, &[path[path.len() - 2]]);
    world.advance_time(
        WORLD_TICK * u32::try_from(s.due.saturating_sub(world.inhabitant_tick())).unwrap(),
    );
    assert!(!world.freight_in_transit().contains(&s));
    assert_eq!(
        world.freight_delivered().get(&s.item),
        Some(&(delivered + u32::from(s.quantity)))
    );
    follow(&mut world, &path[path.len() - 1..]);
    go(&mut world, floor, s.receiver.point, true);
    assert_eq!(count(&world), before + s.quantity);
    assert!(world.take_item(s.receiver, s.item));
    checkpoint("received-boards", &world);
    assert!(world.put_item(s.receiver, s.item));
    let save = world.to_json().unwrap();
    assert_eq!(world.restore_json(&save).unwrap().to_json().unwrap(), save);
    go(&mut world, floor, receiver.tenant.service_door(), false);
    follow(&mut world, &[path[path.len() - 2]]);
    let empty = world
        .works_freight_carts()
        .into_iter()
        .find(|c| c.origin == mill.id)
        .unwrap();
    assert_eq!((empty.quantity, empty.porter_id), (0, porter.porter_id));
    let duration = u32::try_from(2 * (path.len() - 1)).unwrap();
    let mut single = world.restore_json(&world.to_json().unwrap()).unwrap();
    single.advance_time(WORLD_TICK * duration);
    world.advance_time(WORLD_TICK * (duration / 2));
    checkpoint("empty-return", &world);
    let empty_save = world.to_json().unwrap();
    let mut resumed = world.restore_json(&empty_save).unwrap();
    assert_eq!(world.works_freight_carts(), resumed.works_freight_carts());
    resumed.advance_time(WORLD_TICK * (duration - duration / 2));
    assert_eq!(resumed.to_json().unwrap(), single.to_json().unwrap());
    assert!(
        resumed
            .works_freight_carts()
            .iter()
            .all(|c| c.origin != mill.id)
    );
    json!({"porter":porter.porter_name,"porter_id":porter.porter_id,"empty_return_ticks":duration,"fence":fence,"seed":seed,"version":world.generation_version(),"road":district.road,"mill":mill.id,"tenants":district.tenants.len(),"staff":staff,"input":order,"outgoing":s,"route_tiles":path.len(),"midway":halfway,"cold_resume_half_ticks":24,"receiver":receiver.tenant.kind.label(),"before":before,"after":before+s.quantity})
}
