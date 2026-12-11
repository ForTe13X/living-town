use super::venue_walk::{adjacent, follow, route, walk};
use sandbox_world::{
    Sandbox, WORLD_TICK,
    inhabitants::Activity,
    stock::{ItemKind, Process},
};
use serde_json::{Value, json};
use worldgen::{
    IndustrialSite, Point,
    regional::{FactoryMachineKind, RegionalWorld},
    storeys::{FloorPlan, StoreyPosition},
};

fn go(world: &mut Sandbox, floor: &FloorPlan, goal: Point) {
    for _ in 0..100 {
        if let Some(steps) = route(world, floor, goal) {
            follow(world, &steps);
            return;
        }
        world.advance_inhabitants();
    }
    panic!(
        "no path from {:?} to {goal:?} on {}",
        world.player(),
        floor.level
    );
}

fn approach_fixture(world: &mut Sandbox, floor: &FloorPlan, point: Point) {
    let path = adjacent(point)
        .into_iter()
        .filter_map(|p| route(world, floor, p))
        .min_by_key(Vec::len)
        .expect("fixture has an accessible side");
    follow(world, &path);
}

fn flight(world: &mut Sandbox, up: bool) {
    for _ in 0..100 {
        if world.use_stairs(up) {
            return;
        }
        world.advance_inhabitants();
    }
    panic!("blocked flight at {:?}", world.player());
}

fn approach(site: IndustrialSite) -> Vec<Point> {
    let [dx, dy] = site.forward;
    let distance = (site.id.x - site.access.x) * dx + (site.id.y - site.access.y) * dy;
    let mut p = site.access;
    let mut path = vec![p];
    for _ in 1..distance {
        p = Point::new(p.x + dx, p.y + dy);
        path.push(p);
    }
    let door_front = Point::new(site.id.x - dx, site.id.y - dy);
    while p != door_front {
        p = Point::new(
            p.x + (door_front.x - p.x).signum(),
            p.y + (door_front.y - p.y).signum(),
        );
        path.push(p);
    }
    path.push(site.id);
    path
}

// Count the physical batches on the working floor, including hands mid-transfer.
fn goods(world: &Sandbox) -> [i64; 3] {
    [ItemKind::Timber, ItemKind::RoughBoard, ItemKind::Board].map(|item| {
        let bins = world
            .stock_on_floor(0)
            .into_iter()
            .flat_map(|b| b.stacks)
            .filter(|s| s.item == item)
            .map(|s| i64::from(s.quantity))
            .sum::<i64>();
        bins + world
            .mill_floor_workers()
            .iter()
            .filter(|r| r.carrying == Some(item))
            .count() as i64
    })
}

pub fn visit(region: RegionalWorld, mut checkpoint: impl FnMut(&str, &Sandbox)) -> Value {
    let seed = region.seed();
    let site = *region
        .industrial_sites()
        .iter()
        .find(|s| s.mill_gallery().is_some())
        .expect("seed has no fitted gallery mill");
    let gallery = site.mill_gallery().unwrap();
    let [first, second] = gallery.stairs();
    let plan = site.plan();
    let floors = plan.resolved_storeys.as_ref().unwrap();
    let grade = floors.floor(0).unwrap();
    let deck = floors.floor(1).unwrap();
    let top = floors.floor(2).unwrap();
    let road = approach(site);
    let n = road.len();
    let mut world = Sandbox::from_region_at(region, site.access).unwrap();
    assert!(world.active_building_plan().is_none());
    checkpoint("road", &world);
    follow(&mut world, &road[1..n - 1]);
    checkpoint("entrance", &world);
    follow(&mut world, &road[n - 1..]);
    // Leave the receiving bay and stockroom operable before going upstairs.
    walk(&mut world, grade, site.stockroom_door);
    assert!(world.door_open(site.stockroom_door));
    // Carry existing maintenance goods to the two bays of the upstairs rack.
    let mut stores = Vec::new();
    for bin in world.active_stock() {
        for stack in bin.stacks {
            if !matches!(
                stack.item,
                ItemKind::Wrench | ItemKind::Nails | ItemKind::Pencil
            ) || stores.iter().any(|(_, item)| *item == stack.item)
            {
                continue;
            }
            approach_fixture(&mut world, grade, bin.at.point);
            assert!(world.take_item(bin.at, stack.item));
            stores.push((bin.at, stack.item));
            if stores.len() == 2 {
                break;
            }
        }
        if stores.len() == 2 {
            break;
        }
    }
    assert_eq!(stores.len(), 2);
    go(&mut world, grade, first.lower.point);
    flight(&mut world, true);
    for ((_, item), point) in stores.iter().zip(gallery.rack()) {
        approach_fixture(&mut world, deck, point);
        let at = StoreyPosition { point, level: 1 };
        assert!(world.put_item(at, *item));
        assert!(
            world
                .stock_within_reach()
                .iter()
                .any(|s| s.at == at && s.stacks.iter().any(|k| k.item == *item && k.quantity >= 1))
        );
    }
    checkpoint("stocked-gallery", &world);
    go(&mut world, deck, first.upper.point);
    flight(&mut world, false);
    walk(&mut world, grade, site.stockroom_door);
    world.advance_inhabitants();
    let load = *world
        .produce_in_transit()
        .iter()
        .find(|l| l.factory == site.id)
        .expect("mill ordered timber");
    let initial = goods(&world);
    checkpoint("shop-floor", &world);
    go(&mut world, grade, site.id);
    follow(&mut world, &[road[n - 2]]);
    assert!(world.active_building_plan().is_none());
    world.advance_time(WORLD_TICK * u32::try_from(load.due - world.inhabitant_tick()).unwrap());
    assert!(world.produce_received().contains(&load));
    follow(&mut world, &[site.id]);
    go(&mut world, grade, first.lower.point);
    checkpoint("first-stair", &world);
    let mut at_grade = world.restore_json(&world.to_json().unwrap()).unwrap();
    go(&mut at_grade, grade, site.id);
    assert_eq!(at_grade.inhabitant_tick(), world.inhabitant_tick());
    flight(&mut world, true);
    walk(&mut world, deck, gallery.overlook().point);
    let overlook = world.player();
    assert_eq!(world.mill_step_surface(), Some("Metal"));
    assert_eq!(world.mill_inside_fraction(), Some(1.0));
    checkpoint("gallery", &world);
    let free = deck
        .cells
        .iter()
        .filter(|c| world.is_walkable(c.point))
        .count();
    assert_eq!(free, 60);
    let chairs: Vec<_> = deck
        .props
        .iter()
        .filter(|p| p.role == worldgen::PropRole::Chair)
        .collect();
    assert_eq!(chairs.len(), 4);
    for (index, chair) in chairs.iter().enumerate() {
        let steps = adjacent(chair.point)
            .into_iter()
            .filter_map(|p| route(&world, deck, p))
            .min_by_key(Vec::len)
            .unwrap();
        follow(&mut world, &steps);
        let near = world.player();
        follow(&mut world, &[chair.point]);
        if index == 0 {
            let saved = world.to_json().unwrap();
            assert_eq!(
                Sandbox::from_json(&saved).unwrap().to_json().unwrap(),
                saved
            );
        }
        follow(&mut world, &[near]);
    }
    go(&mut world, deck, overlook);
    let at = StoreyPosition {
        point: overlook,
        level: 1,
    };
    let edge = gallery
        .rail_neighbors(at)
        .find(|&p| gallery.is_opening(StoreyPosition { point: p, level: 1 }))
        .expect("guarded overlook");
    assert!(world.mill_guard_between(overlook, edge) && world.mill_guard_between(edge, overlook));
    assert!(!world.mill_guard_between(first.upper.point, first.treads[2]));
    assert!(!world.can_step_between(overlook, edge) && !world.can_step_between(edge, overlook));
    assert!(!world.step(edge.x - overlook.x, edge.y - overlook.y));
    let mut invalid: Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    invalid["player"] = json!(edge);
    assert!(world.restore_json(&invalid.to_string()).is_err());
    assert!(!world.take_item(load.rack, ItemKind::Timber));
    let mut saw = None;
    let mut plane = None;
    let mut origin_tick = None;
    let mut resumed = None;
    let mut compared = 0;
    let mut order_while_above = false;
    let start = world.inhabitant_tick();
    for _ in 0..1300 {
        let clock = world.inhabitant_tick();
        world.advance_inhabitants();
        assert_eq!(world.inhabitant_tick(), clock + 1);
        assert_eq!(world.player(), overlook);
        let workers = world.mill_floor_workers();
        assert!(workers.iter().all(|r| r.at.level == 0));
        if clock - start < 48 {
            at_grade.advance_inhabitants();
            assert_eq!(at_grade.inhabitant_tick(), world.inhabitant_tick());
            assert_eq!(
                at_grade.inhabitants(),
                workers,
                "production-floor roster at tick {}",
                clock + 1
            );
            assert_eq!(at_grade.stock_on_floor(0), world.stock_on_floor(0));
            assert_eq!(at_grade.production_totals(), world.production_totals());
        }
        if let Some(other) = resumed.as_mut() {
            let other: &mut Sandbox = other;
            other.advance_inhabitants();
            assert_eq!(other.to_json().unwrap(), world.to_json().unwrap());
            assert_eq!(other.mill_floor_workers(), workers);
            compared += 1;
            if compared == 48 {
                resumed = None;
            }
        }
        for (kind, output, marker, label) in [
            (
                FactoryMachineKind::HeadSaw,
                ItemKind::RoughBoard,
                &mut saw,
                "watch-saw",
            ),
            (
                FactoryMachineKind::Planer,
                ItemKind::Board,
                &mut plane,
                "watch-planer",
            ),
        ] {
            if marker.is_some() {
                continue;
            }
            if let Some((machine, operator)) =
                site.machines().filter(|m| m.kind == kind).find_map(|m| {
                    workers
                        .iter()
                        .find(|r| {
                            r.at.point == m.operator
                                && r.activity == Activity::Working
                                && r.carrying == Some(output)
                        })
                        .map(|r| (m, r))
                })
            {
                *marker = Some(
                    json!({"tick":clock+1,"machine":machine.anchor,"operator":operator.id,"at":operator.at,"produced":output}),
                );
                checkpoint(label, &world);
                if origin_tick.is_none() {
                    let saved = world.to_json().unwrap();
                    let loaded = Sandbox::from_json(&saved).unwrap();
                    assert_eq!(loaded.to_json().unwrap(), saved);
                    resumed = Some(loaded);
                    origin_tick = Some(clock + 1);
                }
            }
        }
        order_while_above |= world
            .produce_in_transit()
            .iter()
            .any(|l| l.departed > start);
        if saw.is_some()
            && plane.is_some()
            && compared >= 48
            && order_while_above
            && !world.freight_in_transit().is_empty()
        {
            break;
        }
    }
    assert!(
        saw.is_some() && plane.is_some() && compared == 48 && order_while_above,
        "shift stalled: {:?}, saw {saw:?}, plane {plane:?}, compared {compared}, order {order_while_above}, {:?}",
        world.production_totals(),
        world.mill_floor_workers()
    );
    let outgoing = world
        .freight_in_transit()
        .first()
        .expect("finished boards dispatched")
        .clone();
    let finish = goods(&world);
    let received: i64 = world
        .produce_received()
        .iter()
        .map(|l| i64::from(l.quantity))
        .sum();
    let sawn = i64::from(world.production_totals()[&Process::Saw]);
    let planed = i64::from(world.production_totals()[&Process::Plane]);
    let sent: i64 = world
        .freight_in_transit()
        .iter()
        .map(|s| i64::from(s.quantity))
        .sum::<i64>()
        + i64::from(
            world
                .freight_delivered()
                .get(&ItemKind::Board)
                .copied()
                .unwrap_or(0),
        );
    assert_eq!(
        [
            initial[0] + received - sawn,
            initial[1] + sawn - planed,
            initial[2] + planed - sent
        ],
        finish
    );
    let shift_end = world.inhabitant_tick();
    go(&mut world, deck, second.lower.point);
    checkpoint("second-stair", &world);
    flight(&mut world, true);
    assert!(gallery.supports(second.upper));
    assert!(!world.mill_guard_between(second.upper.point, second.treads[2]));
    assert_eq!(world.mill_step_surface(), Some("Concrete"));
    assert_eq!(world.mill_inside_fraction(), Some(1.0));
    checkpoint("upper-landing", &world);
    let vertex = adjacent(world.player())
        .into_iter()
        .find(|&p| route(&world, top, p).is_some())
        .unwrap();
    go(&mut world, top, vertex);
    checkpoint("upper-deck", &world);
    let before = world.mill_floor_workers();
    let top_start = world.inhabitant_tick();
    world.advance_time(WORLD_TICK * 14);
    assert_eq!(world.inhabitant_tick(), top_start + 14);
    assert_eq!(world.player_level(), 2);
    let after = world.mill_floor_workers();
    assert_ne!(before, after);
    assert!(before.iter().map(|p| p.id).eq(after.iter().map(|p| p.id)));
    let top_save = world.to_json().unwrap();
    assert_eq!(
        world.restore_json(&top_save).unwrap().to_json().unwrap(),
        top_save
    );
    go(&mut world, top, second.upper.point);
    flight(&mut world, false);
    go(&mut world, deck, first.upper.point);
    flight(&mut world, false);
    assert_eq!(world.mill_floor_workers(), world.inhabitants());
    go(&mut world, grade, site.id);
    follow(
        &mut world,
        &road[..n - 1].iter().copied().rev().collect::<Vec<_>>(),
    );
    assert_eq!(world.player(), site.access);
    while world.inhabitant_tick() < outgoing.due {
        let wait = outgoing.due - world.inhabitant_tick();
        world.advance_time(WORLD_TICK * u32::try_from(wait).unwrap());
    }
    let delivered = world
        .freight_delivered()
        .get(&ItemKind::Board)
        .copied()
        .unwrap_or(0);
    assert!(
        delivered >= u32::from(outgoing.quantity)
            && !world.freight_in_transit().contains(&outgoing)
    );
    let restored = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    assert_eq!(restored.freight_delivered(), world.freight_delivered());
    checkpoint("return-road", &world);
    json!({"seed":seed,"generator":world.generation_version(),"road":site.access,"personnel_entry":site.id,"upstairs":at,"guarded_void":edge,
        "upper_landing":second.upper,"first_input":load,"upstairs_supplies":stores,"upper_rack":gallery.rack(),"saw":saw,"planer":plane,"arrived_upstairs":start,"left_overlook":shift_end,
        "free_grating_tiles":free,"walked_through_chairs":chairs.len(),"top_landing_shift_ticks":14,"grade_observer_equivalent_ticks":48,"new_order_while_above":order_while_above,"reloaded_at":origin_tick,"identical_ticks":compared,
        "initial_raw_rough_finished":initial,"final_raw_rough_finished":finish,"received_timber":received,"sawn":sawn,"planed":planed,"dispatched_boards":sent,"shipment":outgoing,"delivered_boards":delivered,"return_tick":world.inhabitant_tick()})
}
