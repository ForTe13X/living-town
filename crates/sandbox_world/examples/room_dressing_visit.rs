//! Walk from public pavement into a house, furniture showroom or occupied upper studio.
//! room_dressing_visit OUTPUT_DIRECTORY SEED home|shop|suite GENERATOR_VERSION [DOOR_X DOOR_Y]
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[path = "../tests/common/venue_walk.rs"]
#[allow(dead_code)]
mod venue_walk;
use indoor_walk::{path_to, paths};
use sandbox_world::Sandbox;
use serde_json::{Value, json};
use std::{cmp::Reverse, collections::BTreeMap, error::Error, fs, path::Path};
use worldgen::{
    BuildingPlan, Point,
    furnishing::dressing::{DressingKind, DressingMount, RoomDressing, room_dressings},
    regional::{ROOM_DRESSING_REGION_GENERATOR_VERSION as DRESSED, RegionalWorld, WorksTenantKind},
    storeys::{FloorCellKind, FloorPlan, plan_building},
};

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn subjects(marks: &[RoomDressing]) -> Option<[RoomDressing; 3]> {
    let mut best = None;
    for painting in marks
        .iter()
        .filter(|m| m.kind == DressingKind::Painting && matches!(m.facing, 0 | 3))
    {
        for bonsai in marks.iter().filter(|m| m.kind == DressingKind::Bonsai) {
            for pots in marks.iter().filter(|m| m.kind == DressingKind::Earthenware) {
                let farthest = distance(painting.anchor, pots.anchor)
                    .max(distance(painting.anchor, bonsai.anchor))
                    .max(distance(bonsai.anchor, pots.anchor));
                let score = (farthest, painting.anchor, bonsai.anchor, pots.anchor);
                if best.as_ref().is_none_or(|(current, _)| score < *current) {
                    best = Some((score, [*painting, *bonsai, *pots]));
                }
            }
        }
    }
    best.map(|(_, marks)| marks)
}

fn discover(
    region: &RegionalWorld,
    reference_version: u32,
    family: &str,
    door: Option<Point>,
) -> Option<(BuildingPlan, Vec<Point>)> {
    match family {
        "home" => region
            .fringe_sites()
            .iter()
            .take(if door.is_some() { usize::MAX } else { 192 })
            .filter(|site| door.is_none_or(|p| p == site.id))
            .filter_map(|site| {
                let b = region.fringe_house_plan(site.id)?;
                let floors = plan_building(&b);
                let floor = floors.floor(0)?;
                let marks = subjects(&room_dressings(region.seed(), reference_version, &b, floor))?;
                let upper = floors.floor(1).is_some_and(|f| {
                    !room_dressings(region.seed(), reference_version, &b, f).is_empty()
                });
                let mut road = vec![site.access];
                let depth = distance(site.access, b.door);
                let [dx, dy] = site.forward;
                for i in 1..=depth as i32 {
                    road.push(Point::new(site.access.x + i * dx, site.access.y + i * dy));
                }
                if road.last() != Some(&b.door) {
                    return None;
                }
                let span = distance(marks[0].anchor, marks[1].anchor)
                    .max(distance(marks[2].anchor, marks[1].anchor))
                    .max(distance(marks[0].anchor, marks[2].anchor));
                Some(((span / 3, !upper, span, b.door), b, road))
            })
            .min_by_key(|(score, _, _)| *score)
            .map(|(_, b, r)| (b, r)),
        "shop" => region
            .works_districts()
            .iter()
            .flat_map(|d| &d.tenants)
            .filter(|a| {
                a.tenant.kind == WorksTenantKind::Retail && door.is_none_or(|p| p == a.tenant.door)
            })
            .find_map(|a| {
                let b = a.plan();
                subjects(&room_dressings(
                    region.seed(),
                    reference_version,
                    b,
                    b.resolved_storeys.as_ref()?.floor(0)?,
                ))?;
                Some((b.clone(), a.public_route.clone()))
            }),
        "suite" => region
            .studio_transfers()
            .map(|t| &t.receiver)
            .filter(|s| door.is_none_or(|p| p == s.site.entrance))
            .find_map(|site| {
                let b = site.build_plan(region.seed());
                let f = b.resolved_storeys.as_ref()?.floor(1)?;
                let marks = room_dressings(region.seed(), reference_version, &b, f);
                suite_subjects(&b, &marks)?;
                let delta = site.site.inward;
                let steps = distance(site.street, b.door) as i32;
                let public = (0..=steps)
                    .map(|i| Point::new(site.street.x + i * delta.x, site.street.y + i * delta.y))
                    .collect();
                Some((b, public))
            }),
        _ => None,
    }
}

fn suite_subjects<'a>(
    building: &'a BuildingPlan,
    marks: &[RoomDressing],
) -> Option<(&'a [Point], [RoomDressing; 3])> {
    building
        .dwellings
        .iter()
        .filter(|d| d.entrance.level == 1)
        .find_map(|d| {
            let owned: Vec<_> = marks
                .iter()
                .copied()
                .filter(|m| d.cells.contains(&m.anchor))
                .collect();
            Some((d.cells.as_slice(), subjects(&owned)?))
        })
}

fn viewpoint(
    floor: &FloorPlan,
    reachable: &BTreeMap<Point, Point>,
    marks: &[RoomDressing],
    private: Option<&[Point]>,
) -> Option<Point> {
    // The normal camera looks from the southeast. Leave a short viewing distance
    // in front of the most prominent object, keeping the other subjects nearby.
    reachable
        .keys()
        .copied()
        .filter(|&p| {
            matches!(floor.cell(p), Some(FloorCellKind::Room(_)))
                && private.is_none_or(|cells| cells.contains(&p))
        })
        .min_by_key(|&p| {
            let different_room = marks.len() == 1 && floor.cell(p) != floor.cell(marks[0].anchor);
            let dist = marks.iter().map(|m| distance(p, m.anchor)).max().unwrap();
            let mean_x =
                marks.iter().map(|m| i64::from(m.anchor.x)).sum::<i64>() / marks.len() as i64;
            let mean_y =
                marks.iter().map(|m| i64::from(m.anchor.y)).sum::<i64>() / marks.len() as i64;
            let offset = Point::new(mean_x as i32 + 1, mean_y as i32 + 1);
            (
                different_room,
                dist.saturating_sub(if marks.len() == 1 { 3 } else { 4 }),
                distance(p, offset),
                Reverse(p.x + p.y),
                p,
            )
        })
}

fn details(m: RoomDressing, floor: &FloorPlan) -> Value {
    let mount = match m.mount {
        DressingMount::Wall => json!("wall"),
        DressingMount::Furniture { lateral, depth } => json!({"lateral":lateral,"depth":depth}),
    };
    let role = floor
        .props
        .iter()
        .find(|s| s.point == m.anchor)
        .map(|s| format!("{:?}", s.role));
    json!({"kind":format!("{:?}",m.kind),"anchor":m.anchor,"facing":m.facing,"variant":m.variant,
        "mount":mount,"fixture":role,"room":format!("{:?}",floor.cell(m.anchor))})
}

fn save(
    out: &Path,
    name: &str,
    w: &Sandbox,
    floor: &FloorPlan,
    door: Point,
    marks: &[RoomDressing],
) -> Result<Value, Box<dyn Error>> {
    let p = w.player();
    let filename = format!("{name}.json");
    fs::write(out.join(&filename), w.to_json()?)?;
    Ok(
        json!({"file":filename,"stand":p,"room":format!("{:?}",floor.cell(p)),"level":w.player_level(),
        "resident_count":w.inhabitants().len(),"relative_to_door":[p.x-door.x,p.y-door.y],"subjects":marks.iter().map(|&m|details(m,floor)).collect::<Vec<_>>()}),
    )
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !matches!(args.len(), 4 | 6) || !matches!(args[2].as_str(), "home" | "shop" | "suite") {
        return Err(
            "expected OUTPUT_DIRECTORY SEED home|shop|suite GENERATOR_VERSION [DOOR_X DOOR_Y]"
                .into(),
        );
    }
    let out = Path::new(&args[0]);
    let seed = args[1].parse()?;
    let version = args[3].parse()?;
    let region =
        RegionalWorld::with_version(seed, version).ok_or("unregistered generator version")?;
    let door = if args.len() == 6 {
        Some(Point::new(args[4].parse()?, args[5].parse()?))
    } else {
        None
    };
    let reference_version = region.version().max(DRESSED);
    let (building, road) = discover(&region, reference_version, &args[2], door)
        .ok_or("no furnished registered site with a reachable public approach")?;
    let floors = plan_building(&building);
    let ground = floors.floor(0).ok_or("no ground floor")?;
    let level = i8::from(args[2] == "suite");
    let floor = floors.floor(level).ok_or("selected floor is missing")?;
    // Home and showroom fixtures have identical anchors in versions 53 and 54.
    // Reference marks compose the archived views even though that version has no dressing.
    let reference = room_dressings(seed, reference_version, &building, floor);
    let (private, marks) = if level == 1 {
        let (private, marks) =
            suite_subjects(&building, &reference).ok_or("no furnished upper dwelling")?;
        (Some(private), marks)
    } else {
        (None, subjects(&reference).ok_or("missing subject")?)
    };
    let mut world = Sandbox::from_region_at(region, road[0]).ok_or("invalid public approach")?;
    venue_walk::follow(&mut world, &road[1..]);
    if world.player() != building.door {
        return Err("public route does not reach selected entrance".into());
    }
    if level == 1 {
        let reachable = paths(&world, ground);
        let flight = floors
            .stairs
            .iter()
            .find(|s| {
                s.lower.level == 0 && s.upper.level == 1 && reachable.contains_key(&s.lower.point)
            })
            .ok_or("no reachable upstairs landing")?;
        venue_walk::follow(&mut world, &path_to(&reachable, flight.lower.point));
        if !world.use_stairs(true) {
            return Err("stair passage obstructed".into());
        }
    }
    fs::create_dir_all(out)?;
    let mut shots = Vec::new();
    for (name, subjects) in [
        ("overview", &marks[..]),
        ("painting", &marks[0..1]),
        ("bonsai", &marks[1..2]),
        ("earthenware", &marks[2..3]),
    ] {
        let reachable = paths(&world, floor);
        let stand =
            viewpoint(floor, &reachable, subjects, private).ok_or("no open stand for subjects")?;
        if subjects.len() == 1 && distance(stand, subjects[0].anchor) > 3 {
            return Err(format!("inaccessible {name}").into());
        }
        venue_walk::follow(&mut world, &path_to(&reachable, stand));
        if level == 1 {
            world.advance_inhabitants();
            if world.inhabitants().is_empty() {
                return Err("upper dwelling has no active resident".into());
            }
        }
        shots.push(save(out, name, &world, floor, building.door, subjects)?);
    }
    let final_save = fs::read_to_string(out.join("earthenware.json"))?;
    let restored = Sandbox::from_json(&final_save)?;
    if restored.to_json()? != final_save {
        return Err("checkpoint differs after a cold load".into());
    }
    let actual = room_dressings(seed, version, &building, floor);
    let report = json!({"seed":seed,"generator_version":version,"reference_version":reference_version,"family":args[2],
        "building":format!("{:?}",building.kind),"door":building.door,"road":road[0],"public_steps":road.len()-1,
        "floor_level":level,"floor_dressings":actual.into_iter().map(|m|details(m,floor)).collect::<Vec<_>>(),"shots":shots});
    fs::write(out.join("visit.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{} {} {} public steps, {} saved viewpoints",
        args[2],
        building.door.x,
        road.len() - 1,
        shots.len()
    );
    Ok(())
}
