//! Discover and walk a collector court, visit a personally furnished suite and handle its stock.
#[allow(dead_code)]
#[path = "../tests/common/gallery_visit.rs"]
mod gallery_visit;
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;

use gallery_visit::{Visit, at, public_grade, reach, stop};
use sandbox_world::{Sandbox, WORLD_TICK, stock::ItemKind};
use serde_json::{Value, json};
use std::{error::Error, fs, path::Path};
use worldgen::{
    Point, PropSlot,
    furnishing::lodging::{GuestRoom, GuestTwinFit, guest_rooms},
    regional::{
        COURT_DISTRICT_REGION_GENERATOR_VERSION as VERSION, MotelDistrictFit, RegionalWorld,
    },
    storeys::FloorPlan,
};

type E = Box<dyn Error>;

fn working_side(s: PropSlot) -> Point {
    venue_walk::adjacent(s.point)[usize::from(s.facing)]
}
fn walk(w: &mut Sandbox, floor: &FloorPlan, target: Point) -> Result<(), E> {
    for _ in 0..32 {
        if indoor_walk::paths(w, floor).contains_key(&target) {
            return reach(w, floor, target);
        }
        w.advance_time(WORLD_TICK);
    }
    Err(format!("No usable path to {target:?} on floor {}", floor.level).into())
}
fn handle(w: &mut Sandbox, slot: PropSlot, item: ItemKind) -> Result<(Value, String), E> {
    let pos = at(slot.point, 1);
    let count = |world: &Sandbox| {
        world
            .stock_within_reach()
            .iter()
            .find(|bin| bin.at == pos)
            .and_then(|bin| bin.stacks.iter().find(|s| s.item == item))
            .map_or(0, |s| s.quantity)
    };
    let initial = count(w);
    if initial == 0 {
        return Err(format!("Empty or unreachable {item:?} cabinet").into());
    }
    for _ in 0..initial {
        if !w.take_item(pos, item) {
            return Err("failed to withdraw cabinet stock".into());
        }
    }
    if w.take_item(pos, item) {
        return Err("depleted cabinet produced another item".into());
    }
    let empty_save = w.to_json()?;
    let mut cold = Sandbox::from_json(&empty_save)?;
    if count(&cold) != 0 || cold.inventory() != w.inventory() {
        return Err("stock or carried goods changed after cold load".into());
    }
    for _ in 0..initial {
        if !cold.put_item(pos, item) {
            return Err("cannot return stock to its cabinet".into());
        }
    }
    if count(&cold) != initial {
        return Err("cabinet did not recover its original stock".into());
    }
    *w = cold;
    Ok((
        json!({"at":pos,"item":item,"initial":initial,"cold_empty":true,"restored":initial}),
        empty_save,
    ))
}
fn choose(room: &GuestRoom, district: MotelDistrictFit) -> bool {
    match district {
        MotelDistrictFit::TownCollector => room.counters.len() >= 2,
        MotelDistrictFit::SparseCollector => room.twin_fit == GuestTwinFit::SharedWritingTable,
    }
}
fn main() -> Result<(), E> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let (out, seed, kind, address) = match args.as_slice() {
        [out, seed, kind] => (out, seed, kind, None),
        [out, seed, kind, x, y] => (out, seed, kind, Some(Point::new(x.parse()?, y.parse()?))),
        _ => {
            return Err(
                "usage: court_room_visit OUT SEED town|sparse [PROPERTY_X PROPERTY_Y]".into(),
            );
        }
    };
    let district = match kind.as_str() {
        "town" => MotelDistrictFit::TownCollector,
        "sparse" => MotelDistrictFit::SparseCollector,
        _ => return Err("choose town or sparse".into()),
    };
    let seed = seed.parse()?;
    let region = RegionalWorld::with_version(seed, VERSION).ok_or("unknown generator")?;
    let (m, room) = region
        .motels()
        .iter()
        .filter(|m| {
            m.district_fit() == Some(district) && address.is_none_or(|p| p == m.site.entrance)
        })
        .filter_map(|m| {
            let room = guest_rooms(m.plan(), 1)
                .iter()
                .filter(|r| choose(r, district) && !m.initially_locked(at(r.entrance, 1)))
                .min_by_key(|r| (r.painting.is_none(), r.television.is_none(), r.entrance))?;
            Some((m, room))
        })
        .min_by_key(|(m, r)| {
            (
                r.shared_twin_surface().is_none(),
                r.painting.is_none(),
                m.site.entrance,
            )
        })
        .map(|(m, r)| (m.clone(), r.clone()))
        .ok_or("no unlocked matching room in the selected properties")?;
    let g = m.gallery().ok_or("missing gallery")?;
    let upper = m.floor_on(1).ok_or("missing upper floor")?;
    let grade = public_grade(&m);
    let mut w = Sandbox::from_region_at(region, m.street).ok_or("street start")?;
    let mut v = Visit {
        route: Value::Null,
        saves: Default::default(),
        report: Value::Null,
    };
    let mut stops = vec![];
    stop(&w, "street", &mut v, &mut stops)?;
    let reachable = indoor_walk::paths(&w, &grade);
    let centers = m
        .parking_bays()
        .map(|(a, b)| Point::new(a.x + (b.x - a.x - 1) / 2, a.y + (b.y - a.y - 1) / 2));
    let parking = centers
        .filter(|p| reachable.contains_key(p))
        .min_by_key(|p| (p.x.abs_diff(m.street.x) + p.y.abs_diff(m.street.y), *p))
        .ok_or("no reachable stall center")?;
    walk(&mut w, &grade, parking)?;
    stop(&w, "parking", &mut v, &mut stops)?;
    let desk = g.reception_counter.point;
    let public_side = Point::new(2 * desk.x - g.clerk.x, 2 * desk.y - g.clerk.y);
    walk(&mut w, &grade, public_side)?;
    stop(&w, "reception", &mut v, &mut stops)?;
    let stair = g
        .stairs
        .iter()
        .min_by_key(|s| {
            (
                parking.x.abs_diff(s.lower.point.x) + parking.y.abs_diff(s.lower.point.y),
                s.lower,
            )
        })
        .ok_or("no public stair")?;
    walk(&mut w, &grade, stair.lower.point)?;
    stop(&w, "stair-foot", &mut v, &mut stops)?;
    if !w.use_stairs(true) || w.player() != stair.upper.point {
        return Err("failed to climb actual stair".into());
    }
    stop(&w, "gallery", &mut v, &mut stops)?;
    walk(&mut w, upper, room.outside)?;
    stop(&w, "suite-door", &mut v, &mut stops)?;
    walk(
        &mut w,
        upper,
        room.beds.first().ok_or("room has no bed")?.approach,
    )?;
    stop(&w, "bedroom", &mut v, &mut stops)?;
    let mut cabinets = Vec::new();
    for (i, &bay) in room.counters.iter().enumerate() {
        walk(&mut w, upper, working_side(bay))?;
        stop(&w, &format!("cabinet-{}", i + 1), &mut v, &mut stops)?;
        let (record, empty_save) = handle(
            &mut w,
            bay,
            if i % 2 == 0 {
                ItemKind::StonewareMug
            } else {
                ItemKind::Tea
            },
        )?;
        v.saves
            .insert(format!("cabinet-{}-empty", i + 1), empty_save);
        let restored = w.to_json()?;
        if restored != v.saves[&format!("cabinet-{}", i + 1)] {
            return Err("returning the cabinet stock changed the canonical save".into());
        }
        v.saves
            .insert(format!("cabinet-{}-returned", i + 1), restored);
        cabinets.push(record);
    }
    if let Some(desk) = room.desk {
        walk(&mut w, upper, working_side(desk))?;
        stop(&w, "desk", &mut v, &mut stops)?;
    }
    walk(&mut w, upper, room.bath_door)?;
    stop(&w, "private-bath", &mut v, &mut stops)?;
    walk(&mut w, upper, stair.upper.point)?;
    stop(&w, "return-gallery", &mut v, &mut stops)?;
    if !w.use_stairs(false) {
        return Err("failed to descend".into());
    }
    stop(&w, "return-stair", &mut v, &mut stops)?;
    walk(&mut w, &grade, m.street)?;
    stop(&w, "return-street", &mut v, &mut stops)?;
    let out = Path::new(out);
    fs::create_dir_all(out)?;
    fs::write(
        out.join("route.json"),
        serde_json::to_string_pretty(&json!({"seed":seed,"generator":VERSION,"stops":stops}))?,
    )?;
    for (name, save) in v.saves {
        fs::write(out.join(format!("{name}.json")), save)?;
    }
    let report = json!({"seed":seed,"district":format!("{district:?}"),"building":m.site.entrance,"room":room.entrance,
        "deck":g.deck.len(),"bedroom_tiles":upper.room_region(room.entrance,|_|true).len(),
        "bath_tiles":upper.room_region(room.bath_door,|_|true).len(),"beds":room.beds.len(),
        "upper_rooms":g.guests.len(),"stair_lanes":g.stairs.len(),"parking_stalls":m.parking_bays().count(),
        "cabinet_stock_checks":cabinets,"counter_display":room.counter_dressing().map(|(_,k)|format!("{k:?}"))});
    fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(&report)?,
    )?;
    Ok(())
}
