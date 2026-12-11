use super::venue_walk::{adjacent, follow, route};
use sandbox_world::{Sandbox, inhabitants::Activity, stock::ItemKind};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    Point, PropRole, RoomKind,
    furnishing::dressing::{DressingKind, room_dressings},
    regional::{OfficeStation, RegionalWorld, WorksTenantKind},
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

fn go(world: &mut Sandbox, floor: &FloorPlan, targets: &[Point]) {
    for _ in 0..120 {
        if let Some(path) = targets
            .iter()
            .filter_map(|p| route(world, floor, *p))
            .min_by_key(Vec::len)
        {
            follow(world, &path);
            return;
        }
        world.advance_inhabitants();
    }
    panic!("no path from {:?} to {:?}", world.player(), targets)
}

fn visit_dressings(
    world: &mut Sandbox,
    floor: &FloorPlan,
    save: &mut impl FnMut(&str, &Sandbox),
) -> Value {
    let dressing = room_dressings(
        world.seed(),
        world.generation_version(),
        world.active_building_plan().unwrap(),
        floor,
    );
    let mut counts = BTreeMap::new();
    let mut loans = Vec::new();
    for piece in &dressing {
        *counts.entry(format!("{:?}", piece.kind)).or_insert(0u32) += 1;
    }
    for (kind, item, name) in [
        (DressingKind::Bookcase, ItemKind::ReferenceBook, "bookcase"),
        (
            DressingKind::Earthenware,
            ItemKind::StonewareMug,
            "ceramics",
        ),
    ] {
        let Some(piece) = dressing.iter().find(|piece| piece.kind == kind) else {
            continue;
        };
        let at = StoreyPosition {
            point: piece.anchor,
            level: floor.level,
        };
        go(world, floor, &adjacent(at.point));
        let accessible = |w: &Sandbox| {
            w.stock_within_reach()
                .into_iter()
                .find(|bin| bin.at == at)
                .unwrap()
        };
        let before = accessible(world);
        let quantity = |bin: &sandbox_world::stock::StockContainer| {
            bin.stacks
                .iter()
                .find(|stack| stack.item == item)
                .map_or(0, |stack| stack.quantity)
        };
        let total = quantity(&before);
        save(name, world);
        assert!(world.take_item(at, item));
        let json = world.to_json().unwrap();
        let cold = Sandbox::from_json(&json).unwrap();
        assert_eq!(json, cold.to_json().unwrap());
        assert_eq!(world.inventory(), cold.inventory());
        assert_eq!(quantity(&accessible(&cold)) + 1, total);
        assert!(
            cold.inventory()
                .iter()
                .any(|s| s.item == item && s.quantity > 0)
        );
        *world = cold;
        save(&format!("{name}-borrowed"), world);
        for _ in 1..total {
            assert!(world.take_item(at, item));
        }
        assert_eq!(quantity(&accessible(world)), 0);
        assert!(!world.take_item(at, item));
        save(&format!("{name}-depleted"), world);
        for _ in 0..total {
            assert!(world.put_item(at, item));
        }
        assert_eq!(accessible(world), before);
        loans.push(json!({"kind":name, "at":at, "item":item, "before":total, "while_carried":total-1, "returned":quantity(&accessible(world))}));
    }
    json!({"counts":counts,"loans":loans})
}

/// The same entrance, center aisle and framing can be revisited in an archived world.
pub fn visit(region: RegionalWorld, large: bool, mut save: impl FnMut(&str, &Sandbox)) -> Value {
    let seed = region.seed();
    let version = region.version();
    let addresses = region
        .works_districts()
        .iter()
        .flat_map(|d| &d.tenants)
        .filter(|a| a.tenant.kind == WorksTenantKind::Office);
    let address = if large {
        addresses.max_by_key(|a| a.tenant.width * a.tenant.depth)
    } else {
        addresses
            .filter(|a| a.tenant.width == 19)
            .min_by_key(|a| a.tenant.door)
    }
    .expect("no suitable office in this seed")
    .clone();
    let t = address.tenant;
    let grade = address
        .plan()
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    let road = &address.public_route;
    let mut world = Sandbox::from_region_at(region, road[0]).unwrap();
    let split = road.len() - 6;
    follow(&mut world, &road[1..split]);
    save("approach", &world);
    follow(&mut world, &road[split..]);
    go(&mut world, grade, &[t.point(0, 1)]);
    world.advance_inhabitants();
    save("threshold", &world);
    go(&mut world, grade, &[t.point(0, (t.depth / 2).min(7))]);
    save("overview", &world);
    let dressing = visit_dressings(&mut world, grade, &mut save);
    let mut names = BTreeMap::new();
    let mut stands = BTreeMap::new();
    for p in &grade.props {
        let Some(FloorCellKind::Room(room)) = grade.cell(p.point) else {
            continue;
        };
        let Some(role) = t.office_station(room, p.role) else {
            continue;
        };
        let key = format!("{role:?}");
        *names.entry(key.clone()).or_insert(0u32) += 1;
        stands.entry(key).or_insert((role, p.point));
    }
    if !t.fitted_office {
        return json!({"seed":seed,"version":version,"address":t.door,"fixture_count":grade.props.len(),"overview":world.player()});
    }
    let mut store_visits = Vec::new();
    for (tag, role) in [
        ("reception", OfficeStation::ReceptionDesk),
        ("desk", OfficeStation::ClerkDesk),
        ("files", OfficeStation::ArchiveFiles),
        ("copy", OfficeStation::Copier),
        ("break", OfficeStation::Refreshments),
    ] {
        let Some(&(_, p)) = stands.get(&format!("{role:?}")) else {
            continue;
        };
        go(&mut world, grade, &adjacent(p));
        let at = StoreyPosition { point: p, level: 0 };
        let stock = world
            .stock_within_reach()
            .into_iter()
            .find(|b| b.at == at)
            .unwrap();
        let item = stock.stacks.first().map(|s| s.item);
        if let Some(item) = item {
            assert!(world.take_item(at, item));
            assert!(world.put_item(at, item));
        }
        if tag == "break" {
            assert!(item.is_none_or(|i| i == ItemKind::Tea));
        }
        store_visits
            .push(json!({"place":tag,"point":p,"item":item,"surface":world.works_step_surface()}));
        save(tag, &world);
    }
    let counters: Vec<_> = grade
        .props
        .iter()
        .filter(|p| {
            p.role == PropRole::Counter
                && grade.cell(p.point) == Some(FloorCellKind::Room(RoomKind::Reception))
        })
        .map(|p| p.point)
        .collect();
    go(&mut world, grade, &[t.point(0, 2)]);
    let mut seated = false;
    let mut served = false;
    let mut staff_jobs = BTreeSet::new();
    let mut visitor_id = None;
    let mut cold_at = None;
    for _ in 0..400 {
        world.advance_inhabitants();
        for r in world.inhabitants() {
            if r.occupation == "Office visitor" {
                visitor_id = Some(r.id);
                if let Some(at) = r.seated_at {
                    assert!(grade.props.iter().any(|p| p.point == at.point
                        && p.role == PropRole::Chair
                        && grade.cell(at.point) == Some(FloorCellKind::Room(RoomKind::Reception))));
                    if !seated {
                        save("visitor-seated", &world);
                    }
                    seated = true;
                }
                if r.activity == Activity::Working
                    && counters
                        .iter()
                        .any(|&counter| adjacent(counter).contains(&r.at.point))
                {
                    if !served {
                        save("at-reception", &world);
                    }
                    served = true;
                }
            } else if r.activity == Activity::Working {
                staff_jobs.insert(r.occupation);
            }
        }
        if seated && served && staff_jobs.contains("Office clerk") {
            let s = world.to_json().unwrap();
            let mut cold = Sandbox::from_json(&s).unwrap();
            assert_eq!(s, cold.to_json().unwrap());
            cold_at = Some(world.inhabitant_tick());
            for _ in 0..24 {
                world.advance_inhabitants();
                cold.advance_inhabitants();
                assert_eq!(world.inhabitants(), cold.inhabitants());
                assert_eq!(world.to_json().unwrap(), cold.to_json().unwrap());
            }
            break;
        }
    }
    assert!(
        cold_at.is_some(),
        "office shift stalled, seated={seated} served={served} staff={staff_jobs:?} {:?}",
        world.inhabitants()
    );
    go(&mut world, grade, &[t.service_door()]);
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
    assert_eq!(world.player(), road[0]);
    json!({"seed":seed,"version":version,"address":t.door,"dimensions":[t.width,t.depth],"fixtures":names,"dressing":dressing,"visits":store_visits,"visitor":visitor_id,"seated":seated,"served":served,"staff_at_work":staff_jobs,"cold_resume":cold_at,"identical_ticks":24,"exit":world.player()})
}
