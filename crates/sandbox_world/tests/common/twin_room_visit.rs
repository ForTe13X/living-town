use super::{
    gallery_visit::{Visit, at, count, public_grade, reach, stop},
    indoor_walk::paths,
    venue_walk::adjacent,
};
use sandbox_world::{Sandbox, WORLD_TICK, stock::ItemKind};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
};
use worldgen::{
    Point, RoomKind,
    furnishing::lodging::{GuestRoom, GuestTwinFit, guest_rooms},
    regional::{MotelBuilding, RegionalWorld, TWIN_GUEST_REGION_GENERATOR_VERSION},
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};
type E = Box<dyn Error>;

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn walk(w: &mut Sandbox, f: &FloorPlan, target: Point) -> Result<(), E> {
    for _ in 0..32 {
        if paths(w, f).contains_key(&target) {
            return reach(w, f, target);
        }
        w.advance_time(WORLD_TICK);
    }
    Err(format!("occupied passage from {:?} to {target:?}", w.player()).into())
}

fn stairs(w: &mut Sandbox, to: StoreyPosition) -> Result<(), E> {
    let up = to.level > w.player_level();
    if w.stair_destination(up) != Some(to) {
        return Err("unpaired stair endpoint".into());
    }
    for _ in 0..32 {
        if w.use_stairs(up) {
            return Ok(());
        }
        w.advance_time(WORLD_TICK);
    }
    Err("occupied stair landing".into())
}

fn select(
    seed: u64,
    kind: GuestTwinFit,
    address: Option<Point>,
) -> Result<(RegionalWorld, MotelBuilding), E> {
    let region = RegionalWorld::with_version(seed, TWIN_GUEST_REGION_GENERATOR_VERSION)
        .ok_or("twin-room generator")?;
    let mut matches = Vec::new();
    for m in region
        .motels()
        .iter()
        .filter(|m| m.gallery().is_some() && address.is_none_or(|id| m.site.entrance == id))
    {
        let rooms = guest_rooms(m.plan(), 1);
        let occupied = rooms
            .iter()
            .filter(|r| r.shared_twin_surface().is_some() && !m.initially_locked(at(r.entrance, 1)))
            .min_by_key(|r| (r.service.map(|s| distance(s.point, r.entrance)), r.entrance));
        if let Some(room) = occupied.filter(|r| r.twin_fit == kind) {
            matches.push((m, room));
        }
    }
    let (m, _) = matches
        .into_iter()
        .min_by_key(|(m, r)| {
            let area = m
                .floor_on(1)
                .unwrap()
                .room_region(r.beds[0].head, |_| true)
                .len();
            (
                if kind == GuestTwinFit::SharedDrawers {
                    area.abs_diff(20)
                } else {
                    0
                },
                m.site.entrance,
            )
        })
        .ok_or_else(|| format!("no unlocked occupied {kind:?} gallery pair on seed {seed}"))?;
    let m = m.clone();
    Ok((region, m))
}

pub fn visit(seed: u64, kind: GuestTwinFit, address: Option<Point>) -> Result<Visit, E> {
    let (region, m) = select(seed, kind, address)?;
    let b = m.plan();
    let g = public_grade(&m);
    let upper = m.floor_on(1).unwrap();
    let gallery = m.gallery().unwrap();
    let mut flights = gallery.stairs.clone();
    flights.sort_by_key(|s| (distance(m.site.entrance, s.lower.point), s.lower));
    let first = flights[0];
    let last = *flights.last().unwrap();
    assert_ne!(first, last);
    let mut w = Sandbox::from_region_at(region, m.street).ok_or("public street")?;
    let mut v = Visit {
        route: Value::Null,
        saves: BTreeMap::new(),
        report: Value::Null,
    };
    let mut stops = vec![];
    stop(&w, "street", &mut v, &mut stops)?;
    walk(&mut w, &g, first.lower.point)?;
    stop(&w, "first-stair-foot", &mut v, &mut stops)?;
    stairs(&mut w, first.upper)?;
    stop(&w, "first-landing", &mut v, &mut stops)?;
    w.advance_time(WORLD_TICK);
    let owners: BTreeSet<_> = w
        .inhabitants()
        .into_iter()
        .filter_map(|p| p.guest_bed)
        .collect();
    let room = guest_rooms(b, 1)
        .iter()
        .find(|r| r.twin_fit == kind && r.beds.iter().all(|bed| owners.contains(&at(bed.head, 1))))
        .ok_or_else(|| {
            format!(
                "no two guests assigned to {kind:?} on {:?}; assigned {owners:?}",
                m.site.entrance
            )
        })?;
    walk(&mut w, upper, room.outside)?;
    stop(&w, "room-door", &mut v, &mut stops)?;
    for (bed, name) in room.beds.iter().zip(["bed-one", "bed-two"]) {
        walk(&mut w, upper, bed.approach)?;
        stop(&w, name, &mut v, &mut stops)?;
        assert_eq!(distance(w.player(), bed.head), 1);
        assert!(!w.can_step_between(w.player(), bed.head));
    }
    let drawers = room.nightstand.unwrap();
    let shared = room.shared_twin_surface().unwrap();
    for (slot, name) in [(drawers, "drawers"), (shared, "writing-table")] {
        if name == "writing-table" && shared == drawers {
            continue;
        }
        let side = adjacent(slot.point)[usize::from(slot.facing)];
        walk(&mut w, upper, side)?;
        stop(&w, name, &mut v, &mut stops)?;
    }
    let drawer_side = adjacent(drawers.point)[usize::from(drawers.facing)];
    walk(&mut w, upper, drawer_side)?;
    let bin = at(drawers.point, 1);
    let initial = w
        .stock_within_reach()
        .into_iter()
        .find(|s| s.at == bin)
        .ok_or("accessible real drawers")?;
    assert!(w.take_item(bin, ItemKind::Notebook));
    let taken = w.to_json()?;
    let mut cold = Sandbox::from_json(&taken)?;
    assert_eq!(cold.to_json()?, taken);
    assert!(cold.put_item(bin, ItemKind::Notebook) && w.put_item(bin, ItemKind::Notebook));
    assert_eq!(cold.to_json()?, w.to_json()?);
    assert_eq!(
        w.stock_within_reach()
            .into_iter()
            .find(|s| s.at == bin)
            .unwrap(),
        initial
    );
    v.saves.insert("drawer-item-taken".into(), taken);

    walk(&mut w, upper, room.bath_approach)?;
    let bath_inside = upper.room_region(room.bath_door, |_| true);
    let map = paths(&w, upper);
    let bath = bath_inside
        .iter()
        .copied()
        .filter(|p| {
            upper.cell(*p) == Some(FloorCellKind::Room(RoomKind::Bath)) && map.contains_key(p)
        })
        .min_by_key(|p| (distance(*p, room.bath_door), *p))
        .unwrap_or(room.bath_door);
    walk(&mut w, upper, bath)?;
    stop(&w, "private-bath", &mut v, &mut stops)?;
    v.route = json!({"seed":seed,"generator":TWIN_GUEST_REGION_GENERATOR_VERSION});
    v.report = json!({"building":b.id,"fit":format!("{kind:?}"),"room":at(room.entrance,1),"drawer":bin,
        "drawerSide":at(drawer_side,1),"surface":at(shared.point,1),"drawerInventory":initial.stacks,
        "beds":room.beds.iter().map(|bed|json!({"head":bed.head,"foot":bed.foot,"approach":bed.approach,"facing":bed.facing})).collect::<Vec<_>>(),
        "bedroomCells":upper.room_region(room.beds[0].head, |_|true).len()});
    walk(&mut w, upper, last.upper.point)?;
    stop(&w, "return-landing", &mut v, &mut stops)?;
    stairs(&mut w, last.lower)?;
    stop(&w, "return-stair-foot", &mut v, &mut stops)?;
    walk(&mut w, &g, m.street)?;
    stop(&w, "return-street", &mut v, &mut stops)?;
    v.route["stops"] = json!(stops);
    Ok(v)
}

pub fn service(v: &mut Visit) -> Result<Value, E> {
    let mut w = Sandbox::from_json(&v.saves["private-bath"])?;
    let b = w.active_building_plan().unwrap().clone();
    let target: StoreyPosition = serde_json::from_value(v.report["room"].clone())?;
    let room: &GuestRoom = guest_rooms(&b, 1)
        .iter()
        .find(|r| r.entrance == target.point)
        .unwrap();
    let beds = BTreeSet::from([room.beds[0].head, room.beds[1].head]);
    let drawers = at(room.nightstand.unwrap().point, 1);
    let source = at(
        guest_rooms(&b, 0)
            .iter()
            .find_map(|r| r.service)
            .unwrap()
            .point,
        0,
    );
    let mut rested = BTreeMap::new();
    let mut cleaned = BTreeSet::new();
    let mut events = vec![];
    let mut previous = None;
    let mut both = false;
    let mut restocked = false;
    for _ in 0..360 {
        let before = count(&w, drawers);
        let shelf = count(&w, source);
        w.advance_time(WORLD_TICK);
        let people = w.inhabitants();
        let mut now = 0;
        for p in &people {
            if let Some(head) = p.resting_at.filter(|p| beds.contains(&p.point)) {
                assert_eq!(Some(head), p.guest_bed);
                assert_eq!(head, p.at);
                assert!(w.lodging_bed_used(&b, 1, head.point));
                rested.insert(head.point, p.id);
                now += 1;
            }
        }
        if now == 2 && !both {
            both = true;
            v.saves.insert("both-resting".into(), w.to_json()?);
            let mut viewer = Sandbox::from_json(&w.to_json()?)?;
            let floor = b.resolved_storeys.as_ref().unwrap().floor(1).unwrap();
            walk(&mut viewer, floor, room.beds[0].approach)?;
            assert_eq!(
                viewer
                    .inhabitants()
                    .iter()
                    .filter(|p| p.resting_at.is_some_and(|head| beds.contains(&head.point)))
                    .count(),
                2
            );
            v.saves.insert("occupied-room".into(), viewer.to_json()?);
        }
        let worker = w.gallery_linen_attendant().ok_or("assigned attendant")?;
        let now = worker.linen_bed;
        if let Some(head) = now
            && previous.is_none()
        {
            assert_eq!(
                (worker.linen_for, worker.carrying),
                (Some(target), Some(ItemKind::Cloth))
            );
            assert_eq!(worker.at.level, 0);
            assert_eq!(distance(worker.at.point, source.point), 1);
            assert_eq!(shelf - 1, count(&w, source));
            assert!(beds.contains(&head.point));
            assert!(w.lodging_bed_used(&b, 1, head.point));
            events.push(json!({"op":"pickup","tick":w.inhabitant_tick(),"worker":worker.id,"bed":head,"at":worker.at}));
            if !v.saves.contains_key("linen-in-transit") {
                let save = w.to_json()?;
                let mut warm = w.restore_json(&save)?;
                let mut cold = Sandbox::from_json(&save)?;
                assert_eq!(cold.to_json()?, save);
                for _ in 0..24 {
                    warm.advance_time(WORLD_TICK);
                    cold.advance_time(WORLD_TICK);
                    assert_eq!(cold.to_json()?, warm.to_json()?);
                }
                let mut invalid: Value = serde_json::from_str(&save)?;
                let courier = invalid["life"]["sites"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .filter_map(|s| s["people"].as_array_mut())
                    .flatten()
                    .find(|p| p["linen_bed"] == json!(head.point))
                    .unwrap();
                courier["linen_bed"] = json!(room.bath_door);
                assert!(Sandbox::from_json(&invalid.to_string()).is_err());
                v.saves.insert("linen-in-transit".into(), save);
            }
        }
        if let Some(head) = previous
            && now.is_none()
        {
            let head: StoreyPosition = head;
            assert_eq!(worker.at.level, 1);
            assert_eq!(distance(worker.at.point, drawers.point), 1);
            assert_eq!(before + 1, count(&w, drawers));
            assert!(!w.lodging_bed_used(&b, 1, head.point));
            cleaned.insert(head.point);
            events.push(json!({"op":"handoff","tick":w.inhabitant_tick(),"worker":worker.id,"bed":head,"at":worker.at}));
        }
        if rested.len() == 2 && cleaned == beds {
            break;
        }
        if !restocked
            && cleaned.len() == 1
            && now.is_none()
            && count(&w, source) == 0
            && worker.activity == sandbox_world::inhabitants::Activity::Waiting
        {
            // Grade guests share this store. After an actual stockout, carry one
            // folded linen from the finite upper-stage shelf to the grade stockroom.
            let sandbox_world::WorldSource::Region(region) = w.worldgen() else {
                return Err("gallery parcel".into());
            };
            let motel = region
                .motel_building_at(b.id)
                .ok_or("gallery parcel")?
                .clone();
            let upper = motel.floor_on(1).unwrap();
            let grade = public_grade(&motel);
            let stage = at(room.service.unwrap().point, 1);
            let waiting = w.player();
            let stage_before = count(&w, stage);
            let target_side = |w: &Sandbox, f: &FloorPlan, slot: StoreyPosition| {
                let paths = paths(w, f);
                adjacent(slot.point)
                    .into_iter()
                    .find(|p| paths.contains_key(p) && f.edge_between(*p, slot.point).is_none())
            };
            let side = target_side(&w, upper, stage).ok_or("staged linen working side")?;
            walk(&mut w, upper, side)?;
            assert!(w.take_item(stage, ItemKind::Cloth));
            let flight = *motel
                .gallery()
                .unwrap()
                .stairs
                .iter()
                .min_by_key(|s| distance(s.upper.point, side))
                .unwrap();
            walk(&mut w, upper, flight.upper.point)?;
            stairs(&mut w, flight.lower)?;
            let mut approach = target_side(&w, &grade, source);
            for _ in 0..80 {
                if approach.is_some() {
                    break;
                }
                w.advance_time(WORLD_TICK);
                approach = target_side(&w, &grade, source);
            }
            let side = approach.ok_or("grade reserve working side occupied for 80 ticks")?;
            walk(&mut w, &grade, side)?;
            assert_eq!(count(&w, source), 0);
            assert!(w.put_item(source, ItemKind::Cloth));
            assert_eq!(count(&w, source), 1);
            assert_eq!(count(&w, stage) + 1, stage_before);
            events.push(json!({"op":"restock","tick":w.inhabitant_tick(),"from":stage,"to":source,"remainingStaged":stage_before-1}));
            v.saves.insert("grade-restocked".into(), w.to_json()?);
            walk(&mut w, &grade, flight.lower.point)?;
            stairs(&mut w, flight.upper)?;
            walk(&mut w, upper, waiting)?;
            restocked = true;
        }
        previous = now;
    }
    if rested.len() != 2 || cleaned != beds {
        return Err(format!("incomplete twin stay: grade source {}, rested {rested:?}, clean {cleaned:?}, events {events:?}, worker {:?}, guests {:?}",count(&w,source),w.gallery_linen_attendant(),w.inhabitants()).into());
    }
    assert_ne!(rested[&room.beds[0].head], rested[&room.beds[1].head]);
    v.report["linenEvents"] = json!(events);
    v.report["bothRestingTogether"] = json!(both);
    v.report["replayedTicks"] = json!(24);
    v.report["restockedFromUpperStage"] = json!(restocked);
    v.saves.insert("both-serviced".into(), w.to_json()?);
    for _ in 0..160 {
        let room_clear = w
            .inhabitants()
            .iter()
            .all(|p| p.resting_at.is_none_or(|at| !beds.contains(&at.point)));
        if w.inhabitant_tick() % 128 >= 50 && room_clear {
            v.saves.insert("daytime".into(), w.to_json()?);
            v.report["daytimeTick"] = json!(w.inhabitant_tick());
            let level = w.player_level();
            let mut stops = vec![json!({"name":"daytime","at":at(w.player(),level)})];
            for (i, bed) in room.beds.iter().enumerate() {
                let n = i + 1;
                stops.extend([
                    json!({"name":format!("bedside-{n}"),"at":at(bed.approach,level)}),
                    json!({"name":format!("seated-{n}"),"at":at(bed.head,level),"sit":true}),
                    json!({"name":format!("stood-up-{n}"),"at":at(bed.approach,level)}),
                ]);
            }
            return Ok(json!({"seed":w.seed(),"generator":w.generation_version(),"stops":stops}));
        }
        w.advance_time(WORLD_TICK);
    }
    Err("no daytime interval with two vacant mattresses".into())
}
