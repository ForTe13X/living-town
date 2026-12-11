use super::{
    indoor_walk::{path_to, paths},
    venue_walk::{adjacent, follow},
};
use sandbox_world::{ActionResult, Sandbox};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
};
use worldgen::{
    Point, RoomKind,
    furnishing::lodging::guest_rooms,
    motel::{GalleryReception, MotelSpace},
    regional::{MotelBuilding, MotelContext, RegionalWorld},
    storeys::{FloorCell, FloorCellKind, FloorPlan, StoreyPosition},
};
type E = Box<dyn Error>;

pub struct Visit {
    pub route: Value,
    pub saves: BTreeMap<String, String>,
    pub report: Value,
}
pub(crate) fn at(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}
fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

pub(crate) fn public_grade(m: &MotelBuilding) -> FloorPlan {
    let mut f = m.floor_on(0).unwrap().clone();
    let (lo, hi) = m.parcel_bounds();
    let mut paved: BTreeSet<_> = m.pedestrian_approach().collect();
    for x in lo.x..hi.x {
        for y in lo.y..hi.y {
            let p = Point::new(x, y);
            if m.paving_at(p).is_some() {
                paved.insert(p);
            }
        }
    }
    let outside: Vec<_> = paved
        .into_iter()
        .filter(|p| f.cell(*p).is_none())
        .map(|point| FloorCell {
            point,
            kind: FloorCellKind::Room(RoomKind::Circulation),
        })
        .collect();
    f.cells.extend(outside);
    f.cells.sort_by_key(|c| c.point);
    f
}
pub(crate) fn reach(w: &mut Sandbox, f: &FloorPlan, goal: Point) -> Result<(), E> {
    let map = paths(w, f);
    if !map.contains_key(&goal) {
        return Err(format!(
            "no walking path from {:?} to {goal:?} on {}",
            w.player(),
            f.level
        )
        .into());
    }
    follow(w, &path_to(&map, goal));
    Ok(())
}
pub(crate) fn stop(
    w: &Sandbox,
    name: &str,
    v: &mut Visit,
    stops: &mut Vec<Value>,
) -> Result<(), E> {
    v.saves.insert(name.into(), w.to_json()?);
    stops.push(json!({"name":name,"at":at(w.player(),w.player_level())}));
    Ok(())
}
pub(crate) fn count(w: &Sandbox, at: StoreyPosition) -> u16 {
    w.stock_on_floor(at.level)
        .iter()
        .find(|b| b.at == at)
        .and_then(|b| {
            b.stacks
                .iter()
                .find(|s| s.item == sandbox_world::stock::ItemKind::Cloth)
        })
        .map_or(0, |s| s.quantity)
}

pub fn visit(seed: u64, reception: Option<GalleryReception>) -> Result<Visit, E> {
    let region = RegionalWorld::with_version(seed, 58).ok_or("v58")?;
    let m = region
        .motels()
        .iter()
        .filter(|m| reception.is_none() || m.context == MotelContext::TownNeighborhood)
        .find(|m| {
            m.gallery()
                .is_some_and(|g| reception.is_none_or(|r| g.reception == r))
        })
        .ok_or("gallery motel")?
        .clone();
    let gallery = m.gallery().unwrap();
    let g = public_grade(&m);
    let upper = m.floor_on(1).ok_or("upper floor")?;
    let mut flights = gallery.stairs.clone();
    flights.sort_by_key(|s| (distance(s.lower.point, m.site.entrance), s.lower));
    let first = *flights.first().ok_or("first public stair")?;
    let last = *flights.last().ok_or("second public stair")?;
    assert_ne!(first, last);
    let mut w = Sandbox::from_region_at(region, m.street).ok_or("ordinary street start")?;
    let mut v = Visit {
        route: Value::Null,
        report: Value::Null,
        saves: BTreeMap::new(),
    };
    let mut stops = vec![];
    stop(&w, "street", &mut v, &mut stops)?;
    reach(&mut w, &g, m.site.entrance)?;
    let map = paths(&w, &g);
    let counter = gallery.reception_counter.point;
    let stand = Point::new(
        counter.x + (counter.x - gallery.clerk.x),
        counter.y + (counter.y - gallery.clerk.y),
    );
    reach(&mut w, &g, stand)?;
    stop(&w, "reception", &mut v, &mut stops)?;
    // Handle one actual desk item through the ordinary inventory interaction when the fixture is stocked.
    let desk = at(counter, 0);
    let desk_item = w
        .stock_within_reach()
        .iter()
        .find(|bin| bin.at == desk)
        .and_then(|bin| bin.stacks.first())
        .map(|s| s.item);
    assert_eq!(desk_item, Some(sandbox_world::stock::ItemKind::Notebook));
    let item = desk_item.unwrap();
    assert!(w.take_item(desk, item) && w.put_item(desk, item));
    let book = sandbox_world::stock::ItemKind::ReferenceBook;
    let shelf = w
        .stock_on_floor(0)
        .into_iter()
        .find(|b| {
            m.site.space_at(seed, b.at.point) == Some(MotelSpace::Reception)
                && b.stacks.iter().any(|s| s.item == book)
        })
        .ok_or("readable reception shelf")?;
    let reader = adjacent(shelf.at.point)
        .into_iter()
        .find(|p| map.contains_key(p) && g.edge_between(*p, shelf.at.point).is_none())
        .ok_or("open side of lobby books")?;
    reach(&mut w, &g, reader)?;
    assert!(w.take_item(shelf.at, book));
    let book_out = w.to_json()?;
    let mut cold = Sandbox::from_json(&book_out)?;
    assert_eq!(cold.to_json()?, book_out);
    assert!(cold.put_item(shelf.at, book) && w.put_item(shelf.at, book));
    assert_eq!(w.to_json()?, cold.to_json()?);
    stop(&w, "bookshelf", &mut v, &mut stops)?;
    if gallery.reception == GalleryReception::DeskComputer {
        use worldgen::furnishing::dressing::{DressingKind, room_dressings};
        let desk = room_dressings(
            seed,
            w.generation_version(),
            m.plan(),
            m.floor_on(0).unwrap(),
        )
        .into_iter()
        .find(|mark| {
            mark.kind == DressingKind::Computer
                && m.site.space_at(seed, mark.anchor) == Some(MotelSpace::Reception)
        })
        .ok_or("computer desk in reception")?;
        let approach = adjacent(desk.anchor)
            .into_iter()
            .find(|p| map.contains_key(p) && g.edge_between(*p, desk.anchor).is_none())
            .ok_or("workstation approach")?;
        reach(&mut w, &g, approach)?;
        stop(&w, "computer", &mut v, &mut stops)?;
    }
    if reception.is_some() {
        reach(&mut w, &g, m.street)?;
        stop(&w, "return-street", &mut v, &mut stops)?;
        v.route = json!({"seed":seed,"generator":58,"stops":stops});
        v.report = json!({"building":m.site.entrance,"context":format!("{:?}",m.context),
            "receptionCounter":desk,"clerk":gallery.clerk,"deskItem":desk_item,"bookcase":shelf.at,"replacedBook":book});
        return Ok(v);
    }
    reach(&mut w, &g, first.lower.point)?;
    stop(&w, "first-stair-foot", &mut v, &mut stops)?;
    assert_eq!(w.stair_destination(true), Some(first.upper));
    assert!(w.use_stairs(true));
    stop(&w, "first-landing", &mut v, &mut stops)?;
    assert_eq!(w.to_json()?, Sandbox::from_json(&w.to_json()?)?.to_json()?);
    let mut rails = 0;
    for e in &gallery.rails {
        if gallery.deck.contains(&e.a) && !w.can_step_between(e.a, e.b)
            || gallery.deck.contains(&e.b) && !w.can_step_between(e.b, e.a)
        {
            rails += 1;
        }
    }
    assert_eq!(rails, gallery.rails.len());
    assert!(rails > 0);
    let rooms = guest_rooms(m.plan(), 1);
    let map = paths(&w, upper);
    let room = rooms
        .iter()
        .filter(|r| {
            map.contains_key(&r.outside)
                && map.contains_key(&r.bath_door)
                && map.contains_key(&r.beds[0].approach)
                && !w.door_locked_at(at(r.entrance, 1))
                && !w.door_locked_at(at(r.bath_door, 1))
        })
        .max_by_key(|r| {
            (
                r.painting.is_some(),
                r.television.is_some(),
                r.adornment.is_some(),
                distance(first.upper.point, r.outside),
            )
        })
        .ok_or("accessible upper bedroom and bath")?;
    let locked = rooms
        .iter()
        .filter(|r| map.contains_key(&r.outside) && w.door_locked_at(at(r.entrance, 1)))
        .min_by_key(|r| distance(r.outside, room.outside))
        .ok_or("private neighboring unit")?;
    reach(&mut w, upper, locked.outside)?;
    assert_eq!(w.interact(locked.entrance), ActionResult::DoorLocked);
    assert!(!w.step(
        locked.entrance.x - locked.outside.x,
        locked.entrance.y - locked.outside.y
    ));
    reach(&mut w, upper, room.outside)?;
    stop(&w, "other-wing", &mut v, &mut stops)?;
    reach(&mut w, upper, room.beds[0].approach)?;
    stop(&w, "guest-room", &mut v, &mut stops)?;
    reach(&mut w, upper, room.bath_door)?;
    let map = paths(&w, upper);
    let bath = upper
        .cells
        .iter()
        .filter(|c| {
            c.kind == FloorCellKind::Room(RoomKind::Bath)
                && map.contains_key(&c.point)
                && room
                    .bath
                    .iter()
                    .any(|v| distance(v.slot.point, c.point) == 1)
        })
        .min_by_key(|c| distance(c.point, room.bath_door))
        .map_or(room.bath_door, |c| c.point);
    reach(&mut w, upper, bath)?;
    stop(&w, "private-bath", &mut v, &mut stops)?;
    reach(&mut w, upper, last.upper.point)?;
    stop(&w, "return-landing", &mut v, &mut stops)?;
    assert_eq!(w.stair_destination(false), Some(last.lower));
    assert!(w.use_stairs(false));
    stop(&w, "return-stair-foot", &mut v, &mut stops)?;
    reach(&mut w, &g, m.street)?;
    stop(&w, "return-street", &mut v, &mut stops)?;
    v.route = json!({"seed":seed,"generator":58,"stops":stops});
    v.report = json!({"building":m.site.entrance,"room":at(room.entrance,1),"lockedNeighbor":at(locked.entrance,1),"railEdges":rails,"receptionCounter":desk,"deskItem":desk_item,"bookcase":shelf.at,"replacedBook":book});
    Ok(v)
}

/// Emptying the physical reserve prevents upper-floor deliveries, even with cloth staged upstairs.
pub fn empty_grade_shelf(v: &Visit) -> Result<(), E> {
    use sandbox_world::{WorldSource, stock::ItemKind};
    let mut w = Sandbox::from_json(&v.saves["first-stair-foot"])?;
    let b = w
        .active_building_plan()
        .ok_or("stairs on this parcel")?
        .clone();
    let WorldSource::Region(r) = w.worldgen() else {
        return Err("regional grading".into());
    };
    let m = r.motel_building_at(b.id).unwrap();
    let grade = public_grade(m);
    let upstairs = m.floor_on(1).unwrap().clone();
    let flight = *m
        .gallery()
        .unwrap()
        .stairs
        .iter()
        .find(|s| s.lower.point == w.player())
        .unwrap();
    let source = guest_rooms(&b, 0).iter().find_map(|r| r.service).unwrap();
    let map = paths(&w, &grade);
    let working_side = adjacent(source.point)
        .into_iter()
        .find(|p| map.contains_key(p) && grade.edge_between(*p, source.point).is_none())
        .ok_or("usable grade reserve")?;
    reach(&mut w, &grade, working_side)?;
    let slot = at(source.point, 0);
    let qty = count(&w, slot);
    assert_eq!(qty, 4);
    for _ in 0..qty {
        assert!(w.take_item(slot, ItemKind::Cloth));
    }
    assert!(!w.take_item(slot, ItemKind::Cloth));
    reach(&mut w, &grade, flight.lower.point)?;
    assert!(w.use_stairs(true));
    let viewer: StoreyPosition = serde_json::from_value(
        v.route["stops"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == "private-bath")
            .unwrap()["at"]
            .clone(),
    )?;
    reach(&mut w, &upstairs, viewer.point)?;
    let upper_store = guest_rooms(&b, 1).iter().find_map(|r| r.service).unwrap();
    let reserve = count(&w, at(upper_store.point, 1));
    let mut w = Sandbox::from_json(&w.to_json()?)?;
    for _ in 0..155 {
        w.advance_time(sandbox_world::WORLD_TICK);
        let worker = w.gallery_linen_attendant().ok_or("gallery attendant")?;
        assert_eq!((worker.carrying, worker.deliveries), (None, 0));
    }
    assert!(
        w.inhabitants()
            .iter()
            .filter_map(|p| p.guest_bed)
            .any(|p| w.lodging_bed_used(&b, p.level, p.point))
    );
    assert_eq!(count(&w, slot), 0);
    assert_eq!(
        w.inventory()
            .into_iter()
            .find(|s| s.item == ItemKind::Cloth)
            .unwrap()
            .quantity,
        qty
    );
    assert_eq!(count(&w, at(upper_store.point, 1)), reserve);
    Ok(())
}

pub fn service(v: &mut Visit) -> Result<(), E> {
    use sandbox_world::stock::ItemKind;
    let mut w = Sandbox::from_json(&v.saves["guest-room"])?;
    let b = w.active_building_plan().ok_or("active gallery")?.clone();
    let source = at(
        guest_rooms(&b, 0)
            .iter()
            .find_map(|r| r.service)
            .ok_or("grade source")?
            .point,
        0,
    );
    let mut previous = None;
    let mut worker = None;
    let mut trace = vec![];
    let mut climbed = false;
    let mut delivery = None;
    let mut target = None;
    let mut destination = None;
    let mut supply_before = 0;
    let initial = count(&w, source);
    let flights = b.resolved_storeys.as_ref().unwrap().stairs.clone();
    for _ in 0..450 {
        let last_quantity = count(&w, source);
        w.advance_time(sandbox_world::WORLD_TICK);
        let Some(n) = w.gallery_linen_attendant() else {
            continue;
        };
        assert_eq!(*worker.get_or_insert(n.id), n.id);
        if let Some(ref prev) = previous {
            let prev: &sandbox_world::inhabitants::Resident = prev;
            if prev.at.level != n.at.level {
                assert!(
                    flights
                        .iter()
                        .any(|s| (s.lower == prev.at && s.upper == n.at)
                            || (s.upper == prev.at && s.lower == n.at))
                );
                if n.carrying == Some(ItemKind::Cloth)
                    && prev.carrying == n.carrying
                    && n.at.level == 1
                {
                    climbed = true;
                    v.saves
                        .entry("worker-upstairs".into())
                        .or_insert(w.to_json()?);
                }
            } else {
                assert!(distance(prev.at.point, n.at.point) <= 1);
            }
            if prev.carrying.is_none() && n.carrying == Some(ItemKind::Cloth) && target.is_none() {
                assert_eq!(n.at.level, 0);
                assert_eq!(distance(n.at.point, source.point), 1);
                assert!(count(&w, source) < last_quantity);
                let assigned = n.linen_for.ok_or("signed upper delivery")?;
                assert_eq!(assigned.level, 1);
                let room = guest_rooms(&b, 1)
                    .iter()
                    .find(|r| r.entrance == assigned.point)
                    .unwrap();
                let dest = at(
                    room.wardrobe
                        .or(room.nightstand)
                        .or(room.desk)
                        .unwrap()
                        .point,
                    1,
                );
                target = Some((assigned, room.beds[0].head));
                destination = Some(dest);
                supply_before = count(&w, dest);
                v.saves.insert("pickup".into(), w.to_json()?);
                let mut invalid: Value = serde_json::from_str(&v.saves["pickup"])?;
                let persons = invalid["life"]["sites"]
                    .as_array_mut()
                    .ok_or("serialized shift")?;
                let person = persons
                    .iter_mut()
                    .filter_map(|s| s["people"].as_array_mut())
                    .flatten()
                    .find(|p| p["away_level"] == 0 && p["parcel"] == "cloth")
                    .ok_or("worker in grade custody")?;
                person["away_level"] = json!(2);
                assert!(Sandbox::from_json(&invalid.to_string()).is_err());
                let mut warm = w.restore_json(&w.to_json()?)?;
                let mut cold = Sandbox::from_json(&w.to_json()?)?;
                for _ in 0..24 {
                    warm.advance_time(sandbox_world::WORLD_TICK);
                    cold.advance_time(sandbox_world::WORLD_TICK);
                    assert_eq!(warm.to_json()?, cold.to_json()?);
                }
            }
            if n.deliveries > prev.deliveries && delivery.is_none() {
                let dest = destination.ok_or("real pickup before delivery")?;
                let (_, head) = target.unwrap();
                assert!(
                    climbed
                        && n.at.level == 1
                        && distance(dest.point, n.at.point) == 1
                        && n.carrying.is_none()
                );
                assert_eq!(count(&w, dest), supply_before + 1);
                assert!(!w.lodging_bed_used(&b, 1, head));
                delivery = Some(w.inhabitant_tick());
                v.saves.insert("serviced".into(), w.to_json()?);
            }
        }
        trace.push(json!({"tick":w.inhabitant_tick(),"at":n.at,"activity":n.activity,"carrying":n.carrying,"for":n.linen_for,"source":count(&w,source),"deliveries":n.deliveries}));
        if delivery.is_some() && n.at.level == 0 && distance(n.at.point, source.point) == 1 {
            v.report["housekeeping"] = json!({"id":n.id,"name":n.name,"source":source,"initialCloth":initial,"remainingCloth":count(&w,source),"suite":target.unwrap().0,
                "destination":destination,"serviceTick":delivery,"returnTick":w.inhabitant_tick(),"coldReplayTicks":24,"trace":trace});
            return Ok(());
        }
        previous = Some(n);
    }
    Err(format!("gallery shift incomplete: worker={worker:?} assignment={target:?}, delivered={delivery:?}, last={:?}",previous.map(|p|(p.at,p.activity,p.linen_for))).into())
}
