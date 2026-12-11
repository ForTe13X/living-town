//! Matched street-to-room visits to independently generated televisions and tables.
use super::{
    indoor_walk::{path_to, paths},
    venue_walk::{adjacent, follow},
};
use sandbox_world::{
    Sandbox,
    television::{TelevisionControl as Control, TelevisionState},
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, error::Error};
use worldgen::{
    BuildingPlan, Point, PropRole,
    furnishing::seating::{SeatForm, SeatingGroup, TelevisionFixture, seating_groups},
    regional::{FOCAL_FURNITURE_REGION_GENERATOR_VERSION as CURRENT, RegionalWorld},
    storeys::{FloorCellKind, FloorPlan, StoreyPosition, plan_building},
};

type ErrorBox = Box<dyn Error>;
type Capture<'a> = dyn FnMut(u32, &str, &Sandbox) -> Result<(), ErrorBox> + 'a;
fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Family {
    House,
    Suite,
    Console,
}
impl Family {
    pub fn parse(s: &str) -> Result<Self, ErrorBox> {
        match s {
            "house" => Ok(Self::House),
            "suite" => Ok(Self::Suite),
            "console" => Ok(Self::Console),
            _ => Err("expected house, suite or console".into()),
        }
    }
    fn level(self) -> i8 {
        i8::from(self == Self::Suite)
    }
}
struct Site {
    door: Point,
    street: Point,
    group: SeatingGroup,
    tv: TelevisionFixture,
    room: BTreeSet<Point>,
}
fn select(world: &RegionalWorld, family: Family) -> Result<Site, ErrorBox> {
    let mut best = None;
    let mut consider = |b: &BuildingPlan, street: Point| {
        let m = plan_building(b);
        let Some(f) = m.floor(family.level()) else {
            return;
        };
        let groups = seating_groups(world.seed(), CURRENT, b, f);
        for g in &groups {
            let Some(tv) = g.television else { continue };
            if g.form != SeatForm::Sofa || tv.low_stand != (family != Family::Console) {
                continue;
            }
            let front = matches!(tv.facing, 1 | 2);
            let centered = g
                .seats
                .iter()
                .any(|seat| seat.x == tv.point.x || seat.y == tv.point.y);
            let desired_table = g.coffee_table.is_some() == (family != Family::Suite);
            let room = f.room_region(g.seats[0], |_| true);
            // The observation follows the resident using this sofa. A companion
            // armchair in the same room can be the resident's preferred rest stop.
            let other_chair = groups
                .iter()
                .any(|other| other.form == SeatForm::Armchair && room.contains(&other.seats[0]));
            let score = (
                other_chair,
                family == Family::House && !desired_table,
                !front,
                !desired_table,
                tv.facing != (g.facing + 2) % 4,
                !centered,
                g.side_table.is_some(),
                b.door,
                tv.point,
            );
            if best.as_ref().is_none_or(|(prior, _)| score < *prior) {
                best = Some((
                    score,
                    Site {
                        door: b.door,
                        street,
                        group: g.clone(),
                        tv,
                        room,
                    },
                ));
            }
        }
    };
    if family == Family::Suite {
        for t in world.studio_transfers().take(12) {
            consider(&t.receiver.build_plan(world.seed()), t.receiver.street)
        }
    } else {
        for s in world.fringe_sites().iter().take(192) {
            if let Some(p) = world.fringe_house_plan(s.id) {
                consider(&p, s.access)
            }
        }
    }
    best.map(|(_, s)| s)
        .ok_or_else(|| "no registered sofa with requested screen support".into())
}
fn walk(w: &mut Sandbox, f: &FloorPlan, goal: Point) -> Result<(), ErrorBox> {
    for _ in 0..64 {
        let map = paths(w, f);
        if map.contains_key(&goal) {
            follow(w, &path_to(&map, goal));
            return Ok(());
        }
        w.advance_inhabitants();
    }
    Err(format!("no open route from {:?} to {:?}", w.player(), goal).into())
}
fn enter(
    region: RegionalWorld,
    site: &Site,
    level: i8,
    save: &mut Capture<'_>,
) -> Result<(Sandbox, FloorPlan), ErrorBox> {
    let mut w = Sandbox::from_region_at(region, site.street).ok_or("unavailable public road")?;
    let from = site.street;
    let d = site.door;
    let step = ((d.x - from.x).signum(), (d.y - from.y).signum());
    assert!(step.0 == 0 || step.1 == 0);
    let route: Vec<_> = (1..=distance(from, d) as i32)
        .map(|n| Point::new(from.x + n * step.0, from.y + n * step.1))
        .collect();
    let before = route.len().saturating_sub(5);
    follow(&mut w, &route[..before]);
    save(w.generation_version(), "approach", &w)?;
    follow(&mut w, &route[before..]);
    let b = w
        .active_building_plan()
        .ok_or("missing actual building at entrance")?;
    assert_eq!(b.id, d);
    let m = plan_building(b);
    if level == 1 {
        let f = m.floor(0).ok_or("missing grade floor")?;
        let map = paths(&w, f);
        let stair = m
            .stairs
            .iter()
            .find(|s| s.lower.level == 0 && s.upper.level == 1 && map.contains_key(&s.lower.point))
            .ok_or("no reachable stair flight")?;
        follow(&mut w, &path_to(&map, stair.lower.point));
        if !w.use_stairs(true) {
            return Err("occupied staircase".into());
        }
    }
    Ok((
        w,
        m.floor(level).ok_or("missing destination level")?.clone(),
    ))
}
fn shared_views(
    old: &Sandbox,
    new: &Sandbox,
    old_floor: &FloorPlan,
    f: &FloorPlan,
    s: &Site,
) -> Vec<Point> {
    let a = paths(old, old_floor);
    let b = paths(new, f);
    let g = &s.group;
    let tv = s.tv.point;
    let excluded: Vec<_> = g
        .seats
        .iter()
        .map(|p| adjacent(*p)[usize::from(g.facing)])
        .collect();
    let center = Point::new((tv.x + g.seats[0].x) / 2 + 2, (tv.y + g.seats[0].y) / 2 + 2);
    let mut choices: Vec<_> = s
        .room
        .iter()
        .copied()
        .filter(|p| {
            a.contains_key(p)
                && b.contains_key(p)
                && !excluded.contains(p)
                && matches!(old_floor.cell(*p), Some(FloorCellKind::Room(_)))
        })
        .collect();
    choices.sort_by_key(|p| (distance(*p, center), distance(*p, tv), *p));
    choices
}
fn front(w: &mut Sandbox, f: &FloorPlan, at: Point, facing: u8) -> Result<Point, ErrorBox> {
    let stand = adjacent(at)[usize::from(facing)];
    walk(w, f, stand)?;
    Ok(stand)
}
fn controls(w: &mut Sandbox, op: Control) -> Result<TelevisionState, ErrorBox> {
    w.control_television(op)
        .ok_or_else(|| format!("could not perform {op:?} at {:?}", w.player()).into())
}
fn cold(w: &Sandbox) -> Result<Sandbox, ErrorBox> {
    let state = w.to_json()?;
    let restored = Sandbox::from_json(&state)?;
    assert_eq!(restored.to_json()?, state);
    Ok(restored)
}
fn exchange(
    w: &mut Sandbox,
    f: &FloorPlan,
    site: &Site,
    save: &mut Capture<'_>,
) -> Result<Value, ErrorBox> {
    let Some(prop) = site.group.coffee_table else {
        return Ok(Value::Null);
    };
    let table = StoreyPosition {
        point: prop.point,
        level: f.level,
    };
    let stand = front(w, f, prop.point, prop.facing)?;
    let reachable = |w: &Sandbox| w.stock_within_reach().into_iter().find(|b| b.at == table);
    let bin = reachable(w).ok_or("coffee table has no stock container on working side")?;
    let stack = *bin.stacks.first().ok_or("coffee table generated empty")?;
    let inventory = w.inventory();
    assert!(w.take_item(table, stack.item));
    save(CURRENT, "coffee-taken", w)?;
    let mut loaded = cold(w)?;
    assert_eq!(loaded.inventory(), w.inventory());
    assert_ne!(loaded.inventory(), inventory);
    assert_eq!(reachable(&loaded), reachable(w));
    assert!(loaded.put_item(table, stack.item));
    assert_eq!(reachable(&loaded), Some(bin));
    assert_eq!(loaded.inventory(), inventory);
    *w = loaded;
    Ok(json!({"at":table,"stand":stand,"item":stack.item,"before":stack.quantity}))
}
pub fn visit(seed: u64, family: Family, save: &mut Capture<'_>) -> Result<Value, ErrorBox> {
    let region = RegionalWorld::with_version(seed, CURRENT).ok_or("current region")?;
    let site = select(&region, family)?;
    let level = family.level();
    let before = RegionalWorld::with_version(seed, CURRENT - 1).ok_or("archived region")?;
    let (mut old, archive) = enter(before, &site, level, save)?;
    let (mut w, f) = enter(region, &site, level, save)?;
    let views = shared_views(&old, &w, &archive, &f, &site);
    let view = *views.first().ok_or("no common walkable camera viewpoint")?;
    walk(&mut old, &archive, view)?;
    walk(&mut w, &f, view)?;
    old.advance_inhabitants();
    w.advance_inhabitants();
    if level == 1 {
        assert!(w.occupied_dwelling().is_some() && old.occupied_dwelling().is_some());
    }
    save(CURRENT - 1, "overview", &old)?;
    save(CURRENT, "overview", &w)?;
    assert!(old.television_in_reach().is_none() && old.audible_television().is_none());
    let screen = StoreyPosition {
        point: site.tv.point,
        level,
    };
    let tv = site.tv;
    assert!(!w.is_walkable(tv.point));
    assert!(
        f.props
            .iter()
            .any(|p| p.point == tv.point && p.role == PropRole::Table && p.facing == tv.facing)
    );
    let remote = front(&mut w, &f, tv.point, tv.facing)?;
    assert_eq!(w.television_in_reach(), Some(screen));
    let initial = w.television_state(screen);
    assert!(!initial.powered);
    assert!(w.control_television(Control::NextChannel).is_none());
    assert!(w.audible_television().is_none());
    save(CURRENT, "controls-off", &w)?;
    let on = controls(&mut w, Control::Power)?;
    assert!(on.powered);
    save(CURRENT, "controls-on", &w)?;
    let tuned = controls(&mut w, Control::NextChannel)?;
    assert_ne!(on.channel, tuned.channel);
    save(CURRENT, "tuned", &w)?;
    let raised = controls(&mut w, Control::Louder)?;
    assert!(raised.volume >= on.volume);
    let quieter = controls(&mut w, Control::Quieter)?;
    assert!(quieter.volume <= raised.volume);
    let louder = controls(&mut w, Control::SetVolume(0.6))?;
    w = cold(&w)?;
    assert_eq!(
        w.television_state(screen).volume.to_bits(),
        0.6_f32.to_bits()
    );
    assert_eq!(w.television_state(screen), louder);
    save(CURRENT, "volume", &w)?;
    let off = controls(&mut w, Control::Power)?;
    assert!(!off.powered && off.channel == louder.channel && off.volume == louder.volume);
    w = cold(&w)?;
    assert_eq!(w.television_state(screen), off);
    assert_eq!(
        w.television_state(screen).volume.to_bits(),
        0.6_f32.to_bits()
    );
    assert!(w.audible_television().is_none());
    save(CURRENT, "retained-off", &w)?;
    assert_eq!(controls(&mut w, Control::Power)?, louder);
    let table = exchange(&mut w, &f, &site, save)?;
    walk(&mut w, &f, view)?;
    save(CURRENT, "playing", &w)?;
    let mut seated = None;
    // A visitor can occupy an otherwise valid route to the cushions. Try other
    // shared standing positions by walking there without moving the resident.
    for watcher in views {
        if walk(&mut w, &f, watcher).is_err() {
            continue;
        }
        for _ in 0..128 {
            w.advance_inhabitants();
            if let Some(n) = w.inhabitants().into_iter().find(|n| {
                n.occupation == "Resident"
                    && n.seated_at == Some(n.at)
                    && site.group.seats.contains(&n.at.point)
                    && n.watching == Some(louder.channel)
            }) && w.audible_television().is_some()
            {
                seated = Some(n);
                break;
            }
        }
        if seated.is_some() {
            break;
        }
    }
    let resident = seated.ok_or_else(|| {
        format!(
            "resident did not sit across from audible TV at {:?}, view {:?}",
            site.door, view
        )
    })?;
    let start = w.inhabitant_tick();
    let watching_from = w.player();
    assert_eq!(resident.facing, site.group.facing);
    save(CURRENT, "seated-on", &w)?;
    walk(&mut old, &archive, watching_from)?;
    while old.inhabitant_tick() < start {
        old.advance_inhabitants();
    }
    assert_eq!(old.inhabitant_tick(), start);
    save(CURRENT - 1, "matched-rest", &old)?;
    let mut loaded = cold(&w)?;
    let mut rose = None;
    let mut audible = 0;
    for _ in 0..24 {
        w.advance_inhabitants();
        loaded.advance_inhabitants();
        assert_eq!(w.to_json()?, loaded.to_json()?);
        assert_eq!(w.audible_television(), loaded.audible_television());
        assert_eq!(w.television_state(screen), louder);
        assert_eq!(w.inhabitants(), loaded.inhabitants());
        audible += usize::from(w.audible_television().is_some());
        if rose.is_none()
            && w.inhabitants()
                .iter()
                .any(|n| n.id == resident.id && n.seated_at.is_none())
        {
            rose = Some(w.inhabitant_tick());
            save(CURRENT, "after-rest", &w)?;
        }
    }
    assert!(rose.is_some());
    assert!(audible > 0);
    Ok(json!({
        "seed": seed,
        "family": format!("{family:?}"),
        "door": site.door,
        "street": site.street,
        "public_steps": distance(site.street, site.door),
        "level": level,
        "view": view,
        "watching_from": watching_from,
        "tv": screen,
        "control_stand": remote,
        "tv_facing": tv.facing,
        "low_stand": tv.low_stand,
        "coffee": table,
        "side_cabinet": site.group.side_table,
        "rug": site.group.rug.is_some(),
        "seats": site.group.seats,
        "initial": initial,
        "retuned": louder,
        "retained_off": off,
        "restored_volume_bits": off.volume.to_bits(),
        "resident": resident.id,
        "name": resident.name,
        "cushion": resident.at,
        "facing": resident.facing,
        "watching_station": resident.watching,
        "seated_tick": start,
        "rose_tick": rose,
        "identical_ticks": 24,
        "audible_ticks": audible
    }))
}
