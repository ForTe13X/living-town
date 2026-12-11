//! A second visit beginning with a genuinely lifted plant, ending on the original support.
use super::{
    home_visit::{E, Export, at, dist, pos, walk},
    indoor_walk::{path_to, paths},
    pottery_street::street_path,
    venue_walk::follow,
};
use sandbox_world::{Sandbox, WorldSource};
use serde_json::{Value, json};
use worldgen::{
    BuildingKind, Point, RoomKind,
    furnishing::houseplants::{Houseplant, placement},
    storeys::{FloorCellKind, StairFlight, StoreyPosition},
};

fn stairs(
    w: &mut Sandbox,
    stair: StairFlight,
    up: bool,
    stops: &mut Vec<Value>,
    out: &mut Export,
) -> Result<(), E> {
    let (start, finish) = if up {
        (stair.lower, stair.upper)
    } else {
        (stair.upper, stair.lower)
    };
    let label = if up { "return-up" } else { "carry-down" };
    let f = w
        .active_interior()
        .ok_or("missing source building")?
        .floor(start.level)
        .ok_or("source level")?
        .clone();
    walk(w, &f, start.point)?;
    out.stop(w, &format!("{label}-start"), stops)?;
    if !w.use_stairs(up) || pos(w) != finish {
        return Err("paired staircase blocked".into());
    }
    out.stop(w, &format!("{label}-end"), stops)
}
fn road(w: &mut Sandbox, goal: Point) -> Result<(), E> {
    let route = street_path(w, goal).ok_or("no ordinary outdoor path to neighboring house")?;
    follow(w, &route);
    if w.player() != goal {
        return Err("outdoor walk did not reach building".into());
    }
    Ok(())
}
fn outdoor_neighbor(
    w: &mut Sandbox,
    source: Point,
    stops: &mut Vec<Value>,
    out: &mut Export,
) -> Result<Point, E> {
    let f = w
        .active_interior()
        .ok_or("building")?
        .floor(0)
        .unwrap()
        .clone();
    let WorldSource::Region(region) = w.worldgen() else {
        return Err("requires a regional home".into());
    };
    let site = region
        .fringe_sites()
        .iter()
        .find(|s| s.id == source)
        .ok_or("source driveway")?;
    let street = site.access;
    let mut nearby: Vec<_> = region
        .fringe_sites()
        .iter()
        .filter(|s| s.id != source && dist(s.id, source) <= 240)
        .map(|s| s.id)
        .collect();
    nearby.sort_by_key(|p| (dist(source, *p), *p));
    walk(w, &f, source)?;
    let dx = (street.x - source.x).signum();
    let dy = (street.y - source.y).signum();
    for i in 1..=dist(source, street) as i32 {
        follow(w, &[Point::new(source.x + dx * i, source.y + dy * i)])
    }
    out.stop(w, "outside-with-pot", stops)?;
    let (door, path) = nearby
        .into_iter()
        .find_map(|door| street_path(w, door).map(|path| (door, path)))
        .ok_or("no reachable neighboring driveway within 240 squares")?;
    follow(w, &path);
    if w.active_building_plan()
        .is_none_or(|b| b.id != door || b.kind != BuildingKind::House)
    {
        return Err("neighbor does not own reached doorway".into());
    }
    out.stop(w, "neighbor-entrance", stops)?;
    Ok(street)
}
fn place_at_new_home(w: &mut Sandbox, template: &Houseplant) -> Result<StoreyPosition, E> {
    let b = w.active_building_plan().ok_or("target property")?;
    let f = w
        .active_interior()
        .ok_or("target storeys")?
        .floor(w.player_level())
        .ok_or("target floor")?
        .clone();
    let available = paths(w, &f);
    let mut offers = Vec::new();
    let occupied = w.houseplants_on_floor(f.level);
    for c in &f.cells {
        if c.kind != FloorCellKind::Room(RoomKind::Living)
            || occupied.iter().any(|p| p.plant.anchor == c.point)
        {
            continue;
        }
        if let Some(spot) = placement(w.seed(), w.generation_version(), b, &f, template, c.point)
            && available.contains_key(&spot.approach)
        {
            offers.push((
                path_to(&available, spot.approach).len(),
                spot.anchor,
                spot.approach,
            ))
        }
    }
    offers.sort();
    for (_, point, side) in offers {
        walk(w, &f, side)?;
        let dest = at(point, f.level);
        if w.nearby_plant_destinations().contains(&dest) && w.place_plant(dest) {
            return Ok(dest);
        }
    }
    Err("no reachable legal target in a different living room".into())
}
fn gate(
    w: &Sandbox,
    origin: &Value,
    target: StoreyPosition,
    action: Option<&str>,
    name: &str,
    out: &mut Export,
    stops: &mut Vec<Value>,
) -> Result<(), E> {
    let mut event = json!({"origin":origin,"at":target,"held":w.carried_plant().is_some()});
    if let Some(action) = action {
        event["action"] = json!(action)
    }
    out.save(w, name)?;
    stops.push(json!({"name":name,"at":pos(w),"houseplant":event}));
    Ok(())
}
pub fn carry(mut w: Sandbox, downstairs: bool) -> Result<Export, E> {
    let who = w
        .carried_plant()
        .ok_or("expected the signed plant-held checkpoint from home_plant_visit")?;
    let id = who.origin;
    let origin = serde_json::to_value(id)?;
    let start = pos(&w);
    let mut out = Export::default();
    let mut steps = Vec::new();
    gate(
        &w,
        &origin,
        id.at,
        None,
        "carried-at-home",
        &mut out,
        &mut steps,
    )?;
    let mut transfer = None;
    let mut street = None;
    if downstairs {
        let floors = w.active_interior().ok_or("source apartment")?;
        let f = floors.floor(w.player_level()).ok_or("source storey")?;
        let avail = paths(&w, f);
        let stair = floors
            .stairs
            .iter()
            .copied()
            .filter(|s| {
                s.upper.level == w.player_level()
                    && s.lower.level + 1 == w.player_level()
                    && avail.contains_key(&s.upper.point)
            })
            .min_by_key(|s| dist(s.upper.point, w.player()))
            .ok_or("upper suite has no reachable flight down")?;
        stairs(&mut w, stair, false, &mut steps, &mut out)?;
        transfer = Some(stair);
    } else {
        street = Some(outdoor_neighbor(&mut w, id.building, &mut steps, &mut out)?);
    }
    let dest = place_at_new_home(&mut w, &who.plant)?;
    let target_owner = w.active_building_plan().unwrap().id;
    if downstairs {
        assert_ne!(dest.level, id.at.level)
    } else {
        assert_ne!(target_owner, id.building)
    }
    gate(
        &w,
        &origin,
        dest,
        Some("place"),
        "transport-placed",
        &mut out,
        &mut steps,
    )?;
    assert_eq!(
        w.houseplants_on_floor(dest.level)
            .iter()
            .filter(|p| p.origin == id && p.plant.anchor == dest.point)
            .count(),
        1
    );
    let saved = w.to_json()?;
    w = Sandbox::from_json(&saved)?;
    assert_eq!(w.to_json()?, saved);
    if !w.lift_plant(dest) {
        return Err("failed to reacquire plant after cold load at destination".into());
    }
    gate(
        &w,
        &origin,
        dest,
        Some("lift"),
        "transport-lifted",
        &mut out,
        &mut steps,
    )?;
    if let Some(stair) = transfer {
        stairs(&mut w, stair, true, &mut steps, &mut out)?
    }
    if let Some(public) = street {
        let floor = w.active_interior().unwrap().floor(0).unwrap().clone();
        walk(&mut w, &floor, target_owner)?;
        out.stop(&w, "neighbor-exit", &mut steps)?;
        road(&mut w, public)?;
        out.stop(&w, "home-street", &mut steps)?;
        road(&mut w, id.building)?;
        out.stop(&w, "home-door", &mut steps)?;
    }
    let f = w
        .active_interior()
        .unwrap()
        .floor(id.at.level)
        .unwrap()
        .clone();
    walk(&mut w, &f, start.point)?;
    if !w.place_plant(id.at) {
        return Err("failed to restore the exact original plant".into());
    }
    assert_eq!(
        w.houseplants_on_floor(id.at.level)
            .iter()
            .find(|p| p.origin == id)
            .unwrap()
            .plant,
        who.plant
    );
    assert!(w.carried_plant().is_none());
    assert!(!w.to_json()?.contains("\"plant_moves\""));
    gate(
        &w,
        &origin,
        id.at,
        Some("place"),
        "transport-restored",
        &mut out,
        &mut steps,
    )?;
    out.route(&w, "transport-route", steps);
    out.report = json!({"seed":w.seed(),"generator":w.generation_version(),"origin":id,"destination":{"building":target_owner,"at":dest},"cold_destination_exact":true,"source_restored":true,"returned_on_floor":w.player_level()});
    Ok(out)
}
