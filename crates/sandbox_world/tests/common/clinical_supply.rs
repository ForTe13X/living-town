use super::{
    indoor_walk::{path_to, paths},
    venue_walk::{adjacent, follow},
};
use sandbox_world::{Sandbox, WORLD_TICK, inhabitants::Resident, stock::ItemKind};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    error::Error,
};
use worldgen::{
    Point, PropSlot,
    regional::{CLINICAL_ALCOVE_REGION_GENERATOR_VERSION, ClinicalAlcove, RegionalWorld},
    storeys::{FloorPlan, StoreyPosition},
};

type E = Box<dyn Error>;
fn at(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}
fn front(s: PropSlot) -> Point {
    adjacent(s.point)[s.facing as usize]
}
fn dist(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
fn walk(w: &mut Sandbox, f: &FloorPlan, p: Point) -> Result<(), E> {
    for _ in 0..64 {
        let map = paths(w, f);
        if map.contains_key(&p) {
            follow(w, &path_to(&map, p));
            return Ok(());
        }
        w.advance_time(WORLD_TICK);
    }
    Err(format!("no walk from {:?} to {p:?} on {}", w.player(), f.level).into())
}
fn units(w: &Sandbox, bin: StoreyPosition, item: ItemKind) -> u16 {
    w.stock_on_floor(bin.level)
        .iter()
        .find(|b| b.at == bin)
        .expect("registered stock container")
        .stacks
        .iter()
        .find(|s| s.item == item)
        .map_or(0, |s| s.quantity)
}
fn report_person(w: &Sandbox, counter: StoreyPosition) -> Option<Resident> {
    w.inhabitants()
        .into_iter()
        .find(|p| p.clinical_counter == Some(counter))
}

pub struct Visit {
    pub world: Sandbox,
    pub clinic: ClinicalAlcove,
    pub street_route: Value,
    pub work_route: Value,
    pub report: Value,
    pub saves: BTreeMap<String, String>,
}

// Reject any camera tile that cuts the staff path from a reserve to the operating face.
fn camera(w: &Sandbox, f: &FloorPlan, a: &ClinicalAlcove, inside_store: bool) -> Result<Point, E> {
    let slots: BTreeSet<_> = f.props.iter().map(|s| s.point).collect();
    let open: BTreeSet<_> = a
        .work_cells
        .iter()
        .chain(&a.store_cells)
        .copied()
        .chain([a.store_door])
        .filter(|p| !slots.contains(p))
        .collect();
    let from = front(a.counters[0]);
    let to = front(a.shelves[0]);
    let reachable = paths(w, f);
    let rooms = if inside_store {
        &a.store_cells
    } else {
        &a.work_cells
    };
    let kept = rooms
        .iter()
        .copied()
        .filter(|p| open.contains(p) && reachable.contains_key(p) && *p != from && *p != to)
        .filter(|p| {
            let mut seen = BTreeSet::from([from]);
            let mut queue = VecDeque::from([from]);
            while let Some(q) = queue.pop_front() {
                for n in adjacent(q) {
                    if n != *p && open.contains(&n) && seen.insert(n) {
                        queue.push_back(n);
                    }
                }
            }
            seen.contains(&to)
        });
    kept.min_by_key(|p| (dist(*p, a.store_door), *p))
        .ok_or_else(|| "no free observer tile".into())
}

/// Empty the four distinct reserve bays by hand, wait a shift, then return the
/// same goods to their original shelves without advancing time during handling.
pub fn empty_reserve(v: &mut Visit) -> Result<(), E> {
    let a = &v.clinic;
    let mut w = v.world.restore_json(&v.saves["reserve"])?;
    let view = w.player();
    let f = w.active_interior().unwrap().floor(a.level).unwrap().clone();
    let counter = at(a.counters[0].point, a.level);
    let mut removed = vec![];
    for shelf in a.shelves {
        walk(&mut w, &f, front(shelf))?;
        let bin = at(shelf.point, a.level);
        let stock = w
            .active_stock()
            .into_iter()
            .find(|b| b.at == bin)
            .ok_or("reserve bin")?;
        for s in stock.stacks {
            for _ in 0..s.quantity {
                assert!(w.take_item(bin, s.item));
            }
            removed.push((shelf, s));
        }
    }
    walk(&mut w, &f, view)?;
    let pockets = w.inventory();
    let mut replay = w.restore_json(&w.to_json()?)?;
    for _ in 0..32 {
        w.advance_time(WORLD_TICK);
        replay.advance_time(WORLD_TICK);
        assert_eq!(w.to_json()?, replay.to_json()?);
        let aide = report_person(&w, counter).ok_or("assigned worker")?;
        assert!(aide.carrying.is_none() && aide.deliveries == 0);
    }
    assert_eq!(w.inventory(), pockets);
    assert!(a.shelves.iter().all(|s| {
        w.active_stock()
            .iter()
            .find(|b| b.at.point == s.point)
            .unwrap()
            .stacks
            .is_empty()
    }));
    v.saves.insert("depleted".into(), w.to_json()?);
    for (shelf, stack) in &removed {
        walk(&mut w, &f, front(*shelf))?;
        for _ in 0..stack.quantity {
            assert!(w.put_item(at(shelf.point, a.level), stack.item));
        }
    }
    walk(&mut w, &f, view)?;
    assert!(w.inventory().is_empty());
    for (shelf, stack) in &removed {
        assert_eq!(
            units(&w, at(shelf.point, a.level), stack.item),
            stack.quantity
        );
    }
    v.report["depletion"] = json!({"held_ticks":32,"withdrawals":removed.iter().map(|(s,k)|json!({"at":at(s.point,a.level),"stack":k})).collect::<Vec<_>>(),"pocket_when_empty":pockets,"restored_pocket":w.inventory()});
    v.saves.insert("reserve-restored".into(), w.to_json()?);
    Ok(())
}

pub fn visit(seed: u64, level: i8) -> Result<Visit, E> {
    let version = CLINICAL_ALCOVE_REGION_GENERATOR_VERSION;
    let region = RegionalWorld::with_version(seed, version).ok_or("clinical region")?;
    let (campus, a) = region
        .medical_campuses()
        .iter()
        .find_map(|c| {
            Some((
                c,
                region
                    .clinical_alcoves(c.building().id)
                    .iter()
                    .find(|a| a.level == level)?
                    .clone(),
            ))
        })
        .ok_or("registered inpatient campus")?;
    let b = campus.building().clone();
    let public = campus
        .approaches
        .iter()
        .find(|a| a.door == campus.entrance)
        .ok_or("campus street path")?
        .points
        .clone();
    let floors = b.resolved_storeys.as_ref().ok_or("inpatient floors")?;
    let mut w = Sandbox::from_region_at(region, public[0]).ok_or("public road")?;
    let mut stops = Vec::new();
    let mut saves = BTreeMap::new();
    let mut stop = |name: &str, w: &Sandbox| -> Result<(), E> {
        stops.push(json!({"name":name,"at":at(w.player(),w.player_level())}));
        saves.insert(name.to_string(), w.to_json()?);
        Ok(())
    };
    stop("street", &w)?;
    follow(&mut w, &public[1..]);
    stop("entrance", &w)?;
    for z in 0..level {
        let f = floors.floor(z).ok_or("lower floor")?;
        let flight = floors
            .stairs
            .iter()
            .find(|s| s.lower.level == z && s.upper.level == z + 1)
            .ok_or("matched flight")?;
        walk(&mut w, f, flight.lower.point)?;
        stop(&format!("stair-{z}-foot"), &w)?;
        assert_eq!(w.stair_destination(true), Some(flight.upper));
        assert!(w.use_stairs(true));
        stop(&format!("stair-{}-landing", z + 1), &w)?;
    }
    let f = floors.floor(level).ok_or("selected floor")?;
    let mut shelf_saves = Vec::new();
    let mut waiting = Value::Null;
    if let Some(group) = &a.waiting {
        let sofa = group.sofa[1];
        walk(&mut w, f, front(sofa))?;
        stop("waiting-sofa", &w)?;
        waiting = json!({"seats":group.sofa.map(|s|s.point),"picture_wall":group.picture_wall,"rug":group.rug,
            "facing_seats":group.facing_seats.map(|seats|seats.map(|s|s.point)),"low_table":group.low_table.map(|s|s.point),
            "bookcase":null});
        if let Some(shelf) = group.bookcase {
            walk(&mut w, f, front(shelf))?;
            stop("reading-shelf", &w)?;
            let bin = at(shelf.point, level);
            let item = ItemKind::ReferenceBook;
            let initial = units(&w, bin, item);
            if initial == 0 {
                return Err(format!("registered reading shelf {bin:?} has no books").into());
            }
            for _ in 0..initial {
                assert!(w.take_item(bin, item));
            }
            assert!(!w.take_item(bin, item));
            let empty = w.to_json()?;
            w = w.restore_json(&empty)?;
            assert_eq!(empty, w.to_json()?);
            assert_eq!(units(&w, bin, item), 0);
            assert_eq!(
                w.inventory()
                    .iter()
                    .find(|s| s.item == item)
                    .unwrap()
                    .quantity,
                initial
            );
            shelf_saves.push(("reading-shelf-empty".to_string(), empty));
            for _ in 0..initial {
                assert!(w.put_item(bin, item));
            }
            let returned = w.to_json()?;
            w = w.restore_json(&returned)?;
            assert_eq!(returned, w.to_json()?);
            assert_eq!(units(&w, bin, item), initial);
            assert!(w.inventory().is_empty());
            shelf_saves.push(("reading-shelf-returned".to_string(), returned));
            waiting["bookcase"] = json!({"at":bin,"borrowed":initial,"empty":0,"restored":initial,"pocket_after_return":0});
        }
    }
    if let Some(plant) = a.hall_plant {
        walk(&mut w, f, front(plant))?;
        stop("hall-plant", &w)?;
    }
    if let Some(slot) = a.notice_table {
        walk(&mut w, f, front(slot))?;
        stop("notice-table", &w)?;
    }
    if let Some(slot) = a.desk_computer {
        walk(&mut w, f, front(slot))?;
        stop("hall-desk", &w)?;
    }
    walk(&mut w, f, a.public_door)?;
    stop("nursing-door", &w)?;
    walk(&mut w, f, front(a.counters[0]))?;
    stop("counter", &w)?;
    // The stock trip starts with the reserve door closed. The subsequent street tour
    // walks into the same reserve through that door with ordinary player interaction.
    let work_view = camera(&w, f, &a, false)?;
    walk(&mut w, f, work_view)?;
    stop("before-pickup", &w)?;
    let mut shift = w.restore_json(&w.to_json()?)?;
    walk(&mut w, f, a.store_door)?;
    stop("reserve-door", &w)?;
    walk(&mut w, f, front(a.shelves[0]))?;
    stop("reserve-shelf", &w)?;
    let store_view = camera(&w, f, &a, true)?;
    walk(&mut w, f, store_view)?;
    stop("reserve", &w)?;
    saves.extend(shelf_saves);
    let signed = |p| at(p, level);
    let counter = signed(a.counters[0].point);
    let source = signed(a.shelves[0].point);
    let bandage = ItemKind::Bandage;
    let initial = units(&shift, source, bandage);
    let at_counter = units(&shift, counter, bandage);
    let mut carried = None;
    let mut trace = vec![];
    let mut worker_stops = vec![json!({"name":"stock-shortage","at":signed(work_view)})];
    let mut delivered = false;
    let mut first_custody_tick = None;
    let mut delivered_tick = None;
    for _ in 0..100 {
        shift.advance_time(WORLD_TICK);
        let p = report_person(&shift, counter).ok_or("named aide not scheduled")?;
        let t = shift.inhabitant_tick();
        trace.push(json!({"tick":t,"worker":p,"shelf":units(&shift,source,bandage),"counter":units(&shift,counter,bandage),"store_open":shift.door_open_at(signed(a.store_door))}));
        let carrying = p.carrying == Some(bandage) && p.clinical_source == Some(source);
        if carrying && carried.is_none() {
            assert_eq!(
                (
                    units(&shift, source, bandage),
                    units(&shift, counter, bandage)
                ),
                (initial - 1, at_counter)
            );
            let bytes = shift.to_json()?;
            let replay = shift.restore_json(&bytes)?;
            assert_eq!(bytes, replay.to_json()?);
            assert!(shift.door_open_at(signed(a.store_door)));
            assert_eq!(p.at, signed(front(a.shelves[0])));
            carried = Some(replay);
            saves.insert("in-transit".into(), bytes);
            first_custody_tick = Some(t);
            worker_stops.push(json!({"name":"reserve-pickup","at":signed(work_view),"clinical_supply":{"counter":counter,"source":source,"item":bandage,"phase":"carrying","deliveries":p.deliveries,"source_units":initial-1,"counter_units":at_counter}}));
        } else if let Some(replay) = &mut carried {
            replay.advance_time(WORLD_TICK);
            assert_eq!(shift.to_json()?, replay.to_json()?);
            if !delivered && p.deliveries == 1 {
                assert!(p.carrying.is_none() && p.clinical_source.is_none());
                assert_eq!(p.at, signed(front(a.counters[0])));
                assert_eq!(
                    (
                        units(&shift, source, bandage),
                        units(&shift, counter, bandage)
                    ),
                    (initial - 1, at_counter + 1)
                );
                saves.insert("delivered".into(), shift.to_json()?);
                worker_stops.push(json!({"name":"counter-handoff","at":signed(work_view),"clinical_supply":{"counter":counter,"source":source,"item":bandage,"phase":"delivered","deliveries":1,"source_units":initial-1,"counter_units":at_counter+1}}));
                delivered = true;
                delivered_tick = Some(t);
            }
            if t >= first_custody_tick.unwrap() + 24 && p.deliveries == 3 {
                break;
            }
        }
    }
    if !delivered || report_person(&shift, counter).unwrap().deliveries != 3 {
        return Err(format!("incomplete shift: {}", trace.last().unwrap()).into());
    }
    assert_eq!(units(&shift, counter, ItemKind::Antiseptic), 2);
    saves.insert("restocked".into(), shift.to_json()?);
    let report = json!({"seed":seed,"building":b.id,"level":level,"waiting":waiting,"plant":a.hall_plant.map(|p|signed(p.point)),"source":source,"counter":counter,"observer":signed(work_view),"public_approach":public,"store_door":signed(a.store_door),"initial_shelf":initial,"initial_counter":at_counter,"pickup_tick":first_custody_tick,"handoff_tick":delivered_tick,"matching_cold_ticks":shift.inhabitant_tick()-first_custody_tick.unwrap(),"events":trace});
    Ok(Visit {
        world: w,
        clinic: a,
        street_route: json!({"seed":seed,"generator":version,"stops":stops}),
        work_route: json!({"seed":seed,"generator":version,"stops":worker_stops}),
        report,
        saves,
    })
}
