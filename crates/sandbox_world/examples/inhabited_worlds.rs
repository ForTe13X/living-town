//! Exercise a seed's generated buildings through the normal simulation and save APIs.
//! cargo run --release -p sandbox_world --example inhabited_worlds -- 191 7021 40009
use sandbox_world::{ActionResult, Sandbox, WORLD_TICK, stock::ItemKind};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::Duration,
};
use worldgen::{Feature, Point, regional::SiteKind, storeys::FloorCellKind};

fn stairs(world: &mut Sandbox) -> Option<i8> {
    let start = world.player();
    let stack = world.active_interior()?;
    let floor = stack.floor(world.player_level())?;
    let goals: BTreeMap<_, _> = stack
        .stairs
        .iter()
        .filter_map(|s| {
            if s.upper.level == floor.level {
                Some((s.upper.point, false))
            } else if s.lower.level == floor.level {
                Some((s.lower.point, true))
            } else {
                None
            }
        })
        .collect();
    if goals.is_empty() {
        return None;
    }
    let mut path = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        if let Some(&ascending) = goals.get(&p) {
            let mut steps = vec![];
            let mut dest = p;
            while dest != start {
                steps.push(dest);
                dest = path[&dest];
            }
            for dest in steps.into_iter().rev() {
                let from = world.player();
                if !world.can_step_between(from, dest)
                    && world.interact(dest) != ActionResult::DoorOpened
                {
                    return None;
                }
                if !world.step(dest.x - from.x, dest.y - from.y) {
                    return None;
                }
            }
            return world.use_stairs(ascending).then(|| world.player_level());
        }
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let q = Point::new(p.x + dx, p.y + dy);
            if path.contains_key(&q) || !floor.cell(q).is_some_and(|c| c.walkable()) {
                continue;
            }
            if world.can_step_between(p, q)
                || world.interaction_feature_between(p, q) == Some(Feature::Door)
            {
                path.insert(q, p);
                queue.push_back(q);
            }
        }
    }
    None
}

fn accounted_units(world: &Sandbox) -> Result<BTreeMap<ItemKind, u64>, String> {
    let mut units = BTreeMap::<ItemKind, u64>::new();
    for bin in world.active_stock() {
        for stack in bin.stacks {
            *units.entry(stack.item).or_default() += u64::from(stack.quantity);
        }
    }
    for stack in world.inventory() {
        *units.entry(stack.item).or_default() += u64::from(stack.quantity);
    }
    for item in world
        .inhabitants()
        .into_iter()
        .filter_map(|person| person.carrying)
    {
        *units.entry(item).or_default() += 1;
    }
    let saved: Value = serde_json::from_str(&world.to_json().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if let Some(value) = saved.pointer("/stock/consumed") {
        let consumed: BTreeMap<ItemKind, u64> =
            serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        for (item, count) in consumed {
            *units.entry(item).or_default() += count;
        }
    }
    Ok(units)
}

fn verify(base: &Sandbox, kind: SiteKind) -> Result<Value, String> {
    let seed = base.seed();
    let mut world = base
        .fresh_site_visit(kind)
        .ok_or("no generated visit found")?;
    let initial_level = world.player_level();
    let plan = world
        .active_building_plan()
        .ok_or("start is outside its building")?;
    let id = plan.id;
    let generated = world.worldgen().buildings_in_chunk(id.chunk());
    if !generated.iter().any(|other| other == plan) {
        return Err("start geometry differs from streamed world".into());
    }
    let family = format!("{:?}", plan.kind);
    let interior = world
        .active_interior()
        .ok_or("missing generated interior")?;
    let mut fixtures = 0;
    let mut rooms = BTreeSet::new();
    let mut items = BTreeSet::new();
    let mut floors = vec![];
    for floor in &interior.floors {
        let bins = world.stock_on_floor(floor.level);
        let expected: BTreeSet<_> = floor
            .props
            .iter()
            .filter_map(|slot| {
                let FloorCellKind::Room(room) = floor.cell(slot.point)? else {
                    return None;
                };
                sandbox_world::stock::supports_container(room, slot.role).then_some(slot.point)
            })
            .collect();
        if bins.iter().map(|b| b.at.point).collect::<BTreeSet<_>>() != expected {
            return Err(format!("missing stock surfaces on floor {}", floor.level));
        }
        for b in &bins {
            rooms.insert(format!("{:?}", b.room));
            for s in &b.stacks {
                items.insert(s.item);
            }
        }
        fixtures += bins.len();
        floors.push(floor.level);
    }
    let bin = world
        .nearby_stock()
        .ok_or("arrival has no reachable contents")?;
    let item = bin
        .stacks
        .first()
        .ok_or("newly generated fixture empty")?
        .item;
    if !world.take_item(bin.at, item)
        || !world.put_item(bin.at, item)
        || world.nearby_stock() != Some(bin)
    {
        return Err("working side did not support a reversible transfer".into());
    }
    let before = accounted_units(&world)?;
    let mut split = world
        .restore_json(&world.to_json().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let duration = WORLD_TICK * 24 + Duration::from_millis(191);
    world.advance_time(duration);
    split.advance_time(Duration::from_millis(333));
    let mut restored = split
        .restore_json(&split.to_json().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    restored.advance_time(duration - Duration::from_millis(333));
    if world.to_json().map_err(|e| e.to_string())?
        != restored.to_json().map_err(|e| e.to_string())?
    {
        return Err("frame partition or reload changed the shift".into());
    }
    if before != accounted_units(&world)? {
        return Err("stock, parcels and meals failed to reconcile by item kind".into());
    }
    let people = world.inhabitants();
    let roles: Vec<_> = people.iter().map(|p| p.occupation).collect();
    if roles.is_empty() {
        return Err("occupied visit did not generate an inhabitant".into());
    }
    let accessed = stairs(&mut world);
    let next = if accessed.is_some() {
        world.advance_time(WORLD_TICK * 3);
        Some(
            json!({"level":world.player_level(),"visible_people":world.inhabitants().len(),"fixture_count":world.active_stock().len()}),
        )
    } else {
        None
    };
    Ok(json!({
        "seed": seed,
        "query": kind.slug(),
        "building": family,
        "address": id,
        "initial_level": initial_level,
        "levels": floors,
        "furniture_containers": fixtures,
        "stock_rooms": rooms,
        "items": items,
        "transferred": item,
        "accounted_units_on_visited_floor": before,
        "roles": roles,
        "jobs": people.iter().map(|p| p.jobs).sum::<u32>(),
        "meals": people.iter().map(|p| p.meals).sum::<u32>(),
        "deliveries": people.iter().map(|p| p.deliveries).sum::<u32>(),
        "stairs_reached": next,
        "frame_partition_and_reload_equal": true
    }))
}

fn main() -> Result<(), String> {
    let mut seeds = std::env::args()
        .skip(1)
        .map(|a| a.parse::<u64>().map_err(|_| format!("Invalid seed {a}")))
        .collect::<Result<Vec<_>, _>>()?;
    if seeds.is_empty() {
        seeds = vec![191, 7021, 40009, 8675309, 19088743];
    }
    let mut rows = vec![];
    for seed in seeds {
        let region = Sandbox::new_region(seed).ok_or("region unavailable")?;
        let expedition = Sandbox::new(seed);
        for kind in SiteKind::ALL {
            let base = if kind == SiteKind::Outpost {
                &expedition
            } else {
                &region
            };
            rows.push(verify(base, kind).map_err(|e| format!("{seed} {}: {e}", kind.slug()))?);
        }
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?
    );
    Ok(())
}
