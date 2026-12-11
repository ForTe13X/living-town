use super::{
    indoor_walk::{path_to, paths},
    venue_walk::follow,
};
use sandbox_world::{Sandbox, stock::ItemKind};
use serde_json::{Value, json};
use std::{collections::BTreeMap, error::Error};
use worldgen::{
    BuildingPlan, Point, RoomKind,
    furnishing::lodging::{GuestRoom, guest_rooms},
    hall_hotel::HallHotelProgram,
    regional::{LODGING_FURNITURE_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorCell, FloorCellKind, FloorPlan, StoreyPosition},
};
type E = Box<dyn Error>;
pub struct Evidence {
    pub report: Value,
    pub snapshots: BTreeMap<&'static str, String>,
}

/// Returning to a motel's open court keeps the physical grade shift in range.
pub fn check_court(evidence: &Evidence) -> Result<(), E> {
    use sandbox_world::{ActionResult, WorldSource};
    let mut w = Sandbox::from_json(&evidence.snapshots["carried"])?;
    let b = w.active_building_plan().unwrap().clone();
    let floor = b.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    let door: StoreyPosition = serde_json::from_value(evidence.report["room"].clone())?;
    let room = guest_rooms(&b, 0)
        .iter()
        .find(|r| r.entrance == door.point)
        .unwrap();
    assert!(walk(&mut w, floor, door.point));
    if !w.door_open_at(door) {
        assert_eq!(w.interact(room.outside), ActionResult::DoorOpened);
    }
    follow(&mut w, &[room.outside]);
    let WorldSource::Region(r) = w.worldgen() else {
        return Err("regional motel".into());
    };
    let motel = r.motel_parcel_at(room.outside).ok_or("motor court")?;
    let away = Point::new(
        room.outside.x + room.outside.x - room.entrance.x,
        room.outside.y + room.outside.y - room.entrance.y,
    );
    let clear = super::venue_walk::adjacent(room.outside)
        .into_iter()
        .filter(|p| motel.site.paving_at(*p).is_some() && w.can_step_between(room.outside, *p))
        .min_by_key(|p| (*p != away, *p))
        .ok_or("open court next to private room")?;
    follow(&mut w, &[clear]);
    assert!(w.active_building_plan().is_none());
    let saved = w.to_json()?;
    let mut cold = Sandbox::from_json(&saved)?;
    let owner = evidence.report["worker"][0].as_u64().unwrap();
    let worker = |w: &Sandbox| w.inhabitants().into_iter().find(|p| p.id == owner).unwrap();
    let delivered = worker(&w).deliveries;
    for _ in 0..160 {
        w.advance_time(sandbox_world::WORLD_TICK);
        cold.advance_time(sandbox_world::WORLD_TICK);
        assert_eq!(w.to_json()?, cold.to_json()?);
        assert!(w.active_building_plan().is_none());
        if worker(&w).deliveries == delivered + 1 {
            assert!(!w.lodging_bed_used(&b, 0, room.beds[0].head));
            return Ok(());
        }
    }
    Err("worker failed to complete the assigned suite while observed from the motor court".into())
}

pub fn check_storey_change(evidence: &Evidence) -> Result<(), E> {
    let mut w = Sandbox::from_json(&evidence.snapshots["carried"])?;
    let door: StoreyPosition = serde_json::from_value(evidence.report["room"].clone())?;
    let at: StoreyPosition = serde_json::from_value(evidence.report["destination"].clone())?;
    let before = count(&w, at);
    let plan = w.active_building_plan().unwrap().clone();
    let hotel = plan.resolved_storeys.as_ref().unwrap();
    let f = hotel.floor(door.level).unwrap();
    let map = paths(&w, f);
    let landing = hotel
        .stairs
        .iter()
        .filter(|s| s.upper.level == door.level)
        .map(|s| s.upper.point)
        .find(|p| map.contains_key(p))
        .ok_or("stairs from guest floor")?;
    assert!(walk(&mut w, f, landing) && w.use_stairs(false));
    let saved = w.to_json()?;
    let mut warm = w.restore_json(&saved)?;
    let mut cold = Sandbox::from_json(&saved)?;
    for _ in 0..120 {
        warm.advance_inhabitants();
        cold.advance_inhabitants();
        assert_eq!(warm.to_json()?, cold.to_json()?);
        if count(&cold, at) == before + 1 {
            assert_eq!(cold.player_level(), door.level - 1);
            let head: StoreyPosition = serde_json::from_value(evidence.report["bed"].clone())?;
            assert!(!cold.lodging_bed_used(&plan, head.level, head.point));
            return Ok(());
        }
    }
    Err("the visited guest storey did not complete its delivery above the player".into())
}

pub fn check_empty_shelf(evidence: &Evidence) -> Result<(), E> {
    let mut w = Sandbox::from_json(&evidence.snapshots["arrival"])?;
    let viewer = w.player();
    let source: StoreyPosition = serde_json::from_value(evidence.report["source"].clone())?;
    let plan = w.active_building_plan().unwrap().clone();
    let floor = plan
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(source.level)
        .unwrap();
    let staff = |w: &Sandbox| {
        w.inhabitants()
            .into_iter()
            .find(|r| r.occupation == "Linen attendant")
            .unwrap()
    };
    assert!(w.inhabitants().is_empty());
    let map = paths(&w, floor);
    let side = super::venue_walk::adjacent(source.point)
        .into_iter()
        .find(|p| map.contains_key(p) && floor.edge_between(*p, source.point).is_none())
        .ok_or("public side of the linen shelf")?;
    assert!(walk(&mut w, floor, side));
    let supplied = count(&w, source);
    for _ in 0..supplied {
        assert!(w.take_item(source, ItemKind::Cloth));
    }
    assert_eq!(supplied, 4);
    assert!(!w.take_item(source, ItemKind::Cloth));
    assert!(walk(&mut w, floor, viewer));
    let mut cold = Sandbox::from_json(&w.to_json()?)?;
    for _ in 0..145 {
        cold.advance_inhabitants();
        assert!(staff(&cold).carrying.is_none());
        assert_eq!(staff(&cold).deliveries, 0);
    }
    assert!(
        cold.inhabitants()
            .iter()
            .filter_map(|g| g.guest_bed)
            .any(|bed| cold.lodging_bed_used(&plan, bed.level, bed.point))
    );
    assert_eq!(count(&cold, source), 0);
    assert_eq!(
        cold.inventory()
            .iter()
            .find(|s| s.item == ItemKind::Cloth)
            .map_or(0, |s| s.quantity),
        supplied
    );
    Ok(())
}

/// Follow a pickup through a real latched threshold. The worker holds the
/// same finite parcel until the visitor releases the guest's inside latch.
pub fn check_privacy(evidence: &Evidence) -> Result<(), E> {
    use sandbox_world::ActionResult;
    let mut w = Sandbox::from_json(&evidence.snapshots["carried"])?;
    let viewer = w.player();
    let b = w.active_building_plan().ok_or("guest property")?.clone();
    let floor = b
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(w.player_level())
        .unwrap();
    let at: StoreyPosition = serde_json::from_value(evidence.report["room"].clone())?;
    let room = guest_rooms(&b, at.level)
        .iter()
        .find(|r| r.entrance == at.point)
        .unwrap();
    let bin = StoreyPosition {
        point: room
            .wardrobe
            .or(room.nightstand)
            .or(room.desk)
            .unwrap()
            .point,
        ..at
    };
    let qty = count(&w, bin);
    assert!(walk(&mut w, floor, room.entrance));
    if w.door_open_at(at) {
        assert_eq!(w.interact(room.outside), ActionResult::DoorClosed);
    }
    assert_eq!(w.toggle_door_lock(room.outside), Some(true));
    assert!(walk(&mut w, floor, viewer));
    let locked = w.to_json()?;
    let mut warm = w.restore_json(&locked)?;
    let mut cold = Sandbox::from_json(&locked)?;
    for _ in 0..36 {
        warm.advance_inhabitants();
        cold.advance_inhabitants();
        assert_eq!(warm.to_json()?, cold.to_json()?);
        let worker = cold
            .inhabitants()
            .into_iter()
            .find(|n| n.occupation == "Linen attendant")
            .unwrap();
        assert_eq!(
            (worker.linen_for, worker.carrying),
            (Some(at), Some(ItemKind::Cloth))
        );
        assert!(cold.door_locked_at(at) && !cold.door_open_at(at));
        assert_eq!(count(&cold, bin), qty);
    }
    assert!(walk(&mut cold, floor, room.entrance));
    assert_eq!(cold.toggle_door_lock(room.outside), Some(false));
    assert!(walk(&mut cold, floor, viewer));
    // The unlatched door is still closed. Opening and crossing it are worker actions.
    assert!(!cold.door_open_at(at));
    for _ in 0..120 {
        cold.advance_inhabitants();
        if count(&cold, bin) > qty {
            assert!(cold.door_open_at(at));
            assert!(!cold.lodging_bed_used(&b, at.level, room.beds[0].head));
            return Ok(());
        }
    }
    Err("no handoff after opening the guest latch".into())
}
fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
fn count(world: &Sandbox, at: StoreyPosition) -> u16 {
    world
        .stock_on_floor(at.level)
        .into_iter()
        .find(|b| b.at == at)
        .and_then(|b| b.stacks.into_iter().find(|s| s.item == ItemKind::Cloth))
        .map_or(0, |v| v.quantity)
}
fn walk(world: &mut Sandbox, floor: &FloorPlan, to: Point) -> bool {
    let map = paths(world, floor);
    if !map.contains_key(&to) {
        return false;
    }
    follow(world, &path_to(&map, to));
    true
}

fn arrive(seed: u64, case: &str) -> Result<(Sandbox, BuildingPlan, FloorPlan, Point), E> {
    let region = RegionalWorld::with_version(seed, LODGING_FURNITURE_REGION_GENERATOR_VERSION)
        .ok_or("region")?;
    if case == "motel" {
        let m = region.motels().first().ok_or("motel")?;
        let b = m.plan().clone();
        let street = m.street;
        let door = m.site.entrance;
        let mut f = b
            .resolved_storeys
            .as_ref()
            .unwrap()
            .floor(0)
            .unwrap()
            .clone();
        let (lo, hi) = m.parcel_bounds();
        let mut paved = std::collections::BTreeSet::from_iter(m.pedestrian_approach());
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
        let mut w = Sandbox::from_region_at(region, street).ok_or("public motel street")?;
        if !walk(&mut w, &f, door) {
            return Err("no reception from motel street".into());
        }
        return Ok((w, b, f, street));
    }
    if case != "hall" {
        return Err("choose motel or hall".into());
    }
    let h = region
        .first_hall_hotel(HallHotelProgram::Dining34)
        .ok_or("hall hotel")?;
    let b = h.plan().clone();
    let road = h.street_to_lobby().collect::<Vec<_>>();
    let mut w = Sandbox::from_region_at(region, road[0]).ok_or("public hotel street")?;
    follow(&mut w, &road[1..]);
    let storeys = b.resolved_storeys.as_ref().unwrap();
    let grade = storeys.floor(0).unwrap();
    let stair = storeys
        .stairs
        .iter()
        .find(|s| s.lower.level == 0 && paths(&w, grade).contains_key(&s.lower.point))
        .ok_or("working hotel stairs")?;
    if !walk(&mut w, grade, stair.lower.point) || !w.use_stairs(true) {
        return Err("could not ascend".into());
    }
    let f = storeys.floor(1).unwrap().clone();
    Ok((w, b, f, road[0]))
}
pub fn visit(seed: u64, case: &str) -> Result<Evidence, E> {
    let (mut w, b, f, street) = arrive(seed, case)?;
    let start = w.to_json()?;
    w.advance_inhabitants();
    let guests = w.inhabitants();
    let mut rooms = Vec::new();
    for guest in &guests {
        if let Some(head) = guest.guest_bed
            && let Some(room) = guest_rooms(&b, f.level)
                .iter()
                .find(|r| r.beds.iter().any(|bed| bed.head == head.point))
        {
            rooms.push((room, guest.id))
        }
    }
    if rooms.is_empty() {
        return Err(format!("no assigned rooms {:?} ({})", b.id, f.level).into());
    }
    let w = w.restore_json(&start)?;
    for (room, guest) in rooms {
        let bed = room.beds[0];
        let dest = room.wardrobe.or(room.nightstand).or(room.desk).unwrap();
        let map = paths(&w, &f);
        let mut viewers: Vec<_> = f
            .room_region(bed.head, |_| true)
            .into_iter()
            .filter(|p| {
                map.contains_key(p)
                    && *p != bed.approach
                    && *p != room.entrance
                    && *p != room.bath_approach
            })
            .collect();
        viewers.sort_by_key(|p| {
            (
                distance(*p, dest.point) <= 1,
                distance(*p, bed.approach),
                *p,
            )
        });
        eprintln!(
            "suite {:?}: {} accessible viewpoints",
            room.entrance,
            viewers.len()
        );
        for viewer in viewers.into_iter().take(10) {
            let mut visit = w.restore_json(&start)?;
            if !walk(&mut visit, &f, viewer) {
                continue;
            }
            match observe(&mut visit, &b, room, guest) {
                Ok(mut evidence) => {
                    evidence.report["seed"] = json!(seed);
                    evidence.report["case"] = json!(case);
                    evidence.report["public_street"] = json!(street);
                    evidence.report["property"] = json!(b.id);
                    evidence.report["player"] = json!(viewer);
                    evidence.report["level"] = json!(f.level);
                    return Ok(evidence);
                }
                Err(error) => eprintln!("suite {:?}, viewer {viewer:?}: {error}", room.entrance),
            }
        }
    }
    Err(format!("no completed room service from {:?}", b.id).into())
}
fn observe(
    w: &mut Sandbox,
    b: &BuildingPlan,
    room: &GuestRoom,
    guest_id: u64,
) -> Result<Evidence, E> {
    let mut snapshots = BTreeMap::from([("arrival", w.to_json()?)]);
    let mut trace = Vec::new();
    let at = |p| StoreyPosition {
        point: p,
        level: w.player_level(),
    };
    let bed = at(room.beds[0].head);
    let door = at(room.entrance);
    let depot = at(room.service.unwrap().point);
    let bin = at(room
        .wardrobe
        .or(room.nightstand)
        .or(room.desk)
        .unwrap()
        .point);
    let before = (count(w, depot), count(w, bin));
    let mut prior_stock = before;
    let mut pickup_from = None;
    let mut return_tick = None;
    let mut worker_id = None;
    let mut cold: Option<Sandbox> = None;
    let mut replay = 0;
    let mut clear_tick = None;
    let mut prior = None;
    let mut pickup = None;
    let mut delivered = None;
    let mut served = false;
    for _ in 0..260 {
        w.advance_inhabitants();
        if let Some(other) = &mut cold {
            other.advance_inhabitants();
            assert_eq!(w.to_json()?, other.to_json()?);
            assert_eq!(w.inhabitants(), other.inhabitants());
            replay += 1;
        }
        let people = w.inhabitants();
        let guest = people
            .iter()
            .find(|p| p.id == guest_id)
            .ok_or("missing guest")?;
        let worker = people
            .iter()
            .find(|p| p.occupation == "Linen attendant")
            .ok_or("missing linen worker")?;
        let used = w.lodging_bed_used(b, bed.level, bed.point);
        if prior
            .as_ref()
            .is_some_and(|p| distance(*p, worker.at.point) > 1)
        {
            return Err("noncardinal linen worker motion".into());
        }
        prior = Some(worker.at.point);
        worker_id = Some((worker.id, worker.name.clone()));
        let stock = (count(w, depot), count(w, bin));
        trace.push(json!({
            "tick":w.inhabitant_tick(), "at":worker.at, "carrying":worker.carrying,
            "for":worker.linen_for, "deliveries":worker.deliveries, "bed_used":used,
            "guest_at":guest.at, "resting_at":guest.resting_at, "source_units":stock.0,
            "suite_units":stock.1, "door_open":w.door_open_at(door)
        }));
        if guest.resting_at == Some(bed) {
            assert!(used);
            if !snapshots.contains_key("occupied") {
                snapshots.insert("occupied", w.to_json()?);
            }
        }
        if guest.resting_at.is_none()
            && used
            && snapshots.contains_key("occupied")
            && !snapshots.contains_key("used")
        {
            snapshots.insert("used", w.to_json()?);
        }
        if worker.linen_for == Some(door)
            && worker.carrying == Some(ItemKind::Cloth)
            && pickup.is_none()
        {
            assert_eq!(stock.1, before.1);
            assert_eq!(stock.0 + 1, prior_stock.0);
            pickup_from = Some(prior_stock);
            pickup = Some(stock);
            let saved = w.to_json()?;
            let loaded = Sandbox::from_json(&saved)?;
            assert_eq!(loaded.to_json()?, saved);
            cold = Some(loaded);
            snapshots.insert("carried", saved);
        }
        if pickup.is_some()
            && worker.carrying.is_none()
            && !used
            && !served
            && stock.1 == before.1 + 1
        {
            served = true;
            assert_eq!(stock.1, prior_stock.1 + 1);
            delivered = Some(stock);
            clear_tick = Some(w.inhabitant_tick());
            assert_ne!(guest.resting_at, Some(bed));
            snapshots.insert("serviced", w.to_json()?);
        }
        if served
            && !snapshots.contains_key("returned")
            && distance(worker.at.point, depot.point) == 1
            && worker.carrying.is_none()
        {
            return_tick = Some(w.inhabitant_tick());
            snapshots.insert("returned", w.to_json()?);
        }
        prior_stock = stock;
        if return_tick.is_some() && replay >= 24 && snapshots.contains_key("used") {
            break;
        }
    }
    if return_tick.is_none() || replay < 24 || !snapshots.contains_key("used") {
        return Err(format!("unserved {:?}; last sample {:?}", door, trace.last()).into());
    }
    Ok(Evidence {
        snapshots,
        report: json!({
            "room":door, "bed":bed, "source":depot, "destination":bin, "guest_id":guest_id,
            "worker":worker_id, "before":before, "before_pickup":pickup_from, "pickup":pickup,
            "handoff":delivered, "service_tick":clear_tick, "return_tick":return_tick,
            "identical_replay_ticks":replay, "trace":trace
        }),
    })
}
