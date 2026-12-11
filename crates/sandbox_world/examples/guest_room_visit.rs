//! Walk a registered lodging property from its public street to a bedroom and its bath.
//! Each checkpoint is an ordinary save, loadable with the sandbox client's --resume option.
#[path = "../tests/common/indoor_walk.rs"]
#[allow(dead_code)]
mod indoor_walk;
#[path = "../tests/common/venue_walk.rs"]
#[allow(dead_code)]
mod venue_walk;

use sandbox_world::{ActionResult, Sandbox, television::TelevisionControl};
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, BinaryHeap},
    env,
    error::Error,
    fs,
    path::Path,
};
use worldgen::{
    BuildingPlan, Feature, Point, Terrain,
    furnishing::lodging::{GuestAdornment, GuestRoom, guest_rooms},
    hall_hotel::HallHotelProgram,
    regional::{
        GALLERY_MOTEL_REGION_GENERATOR_VERSION, LODGING_FURNITURE_REGION_GENERATOR_VERSION,
        RegionalWorld,
    },
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

type VisitResult<T> = Result<T, Box<dyn Error>>;
fn at(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}
fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

struct Walk {
    world: Sandbox,
    steps: Vec<StoreyPosition>,
    doors: Vec<StoreyPosition>,
}

// Include the outside walk at grade. Upper storeys must always have structural support.
fn path(world: &Sandbox, floor: &FloorPlan, goal: Point) -> Option<Vec<Point>> {
    let start = world.player();
    let mut open = BinaryHeap::from([Reverse((distance(start, goal), 0u32, start))]);
    let mut best = BTreeMap::from([(start, 0u32)]);
    let mut parent = BTreeMap::from([(start, start)]);
    let solids: BTreeSet<_> = floor
        .props
        .iter()
        .map(|slot| slot.point)
        .chain(
            world
                .inhabitants()
                .iter()
                .filter(|r| r.at.level == floor.level)
                .map(|r| r.at.point),
        )
        .collect();
    while let Some(Reverse((_, cost, p))) = open.pop() {
        if cost != best[&p] {
            continue;
        }
        if p == goal {
            return Some(indoor_walk::path_to(&parent, p));
        }
        for q in venue_walk::adjacent(p) {
            if solids.contains(&q)
                || distance(start, q) + distance(q, goal) > distance(start, goal) + 128
            {
                continue;
            }
            let edge = floor.edge_between(p, q).map(|e| e.kind);
            let cell = floor.cell(q);
            let door = match edge {
                Some(FloorEdgeKind::Door { anchor }) => Some(anchor),
                Some(_) => continue,
                None if cell == Some(FloorCellKind::Door) => Some(q),
                None => None,
            };
            if let Some(kind) = cell {
                if !kind.walkable() {
                    continue;
                }
            } else if floor.level != 0 || !world.tile(q).walkable() {
                continue;
            }
            // Prefer the public approach and open doors. Detours remain possible.
            let mut step = 1;
            if let Some(anchor) = door {
                if world.door_locked_at(at(anchor, floor.level)) {
                    continue;
                }
                if !world.door_open_at(at(anchor, floor.level)) {
                    step += 4;
                }
            }
            let next = cost + step;
            if best.get(&q).is_none_or(|&v| next < v) {
                best.insert(q, next);
                parent.insert(q, p);
                open.push(Reverse((next + distance(q, goal), next, q)));
            }
        }
    }
    None
}

impl Walk {
    fn go(&mut self, f: &FloorPlan, goal: Point) -> VisitResult<()> {
        for _ in 0..16 {
            if let Some(steps) = path(&self.world, f, goal) {
                for q in steps {
                    let p = self.world.player();
                    if !self.world.can_step_between(p, q) {
                        if self.world.interaction_feature_between(p, q) != Some(Feature::Door)
                            || self.world.interact(q) != ActionResult::DoorOpened
                        {
                            return Err(format!(
                                "passage rejected at {p:?} → {q:?} on {}",
                                f.level
                            )
                            .into());
                        }
                        self.doors.push(at(q, f.level));
                    }
                    if !self.world.step(q.x - p.x, q.y - p.y) {
                        return Err(format!("step rejected at {p:?} → {q:?} on {}", f.level).into());
                    }
                    self.steps.push(at(q, f.level));
                }
                return Ok(());
            }
            self.world.advance_inhabitants();
        }
        Err(format!(
            "no route from {:?} to {goal:?} on {}",
            self.world.player(),
            f.level
        )
        .into())
    }
    fn save(&self, out: &Path, name: &str) -> VisitResult<()> {
        fs::write(out.join(format!("{name}.json")), self.world.to_json()?)?;
        Ok(())
    }
    fn enter_floor(&mut self, plan: &BuildingPlan, level: i8) -> VisitResult<()> {
        let s = plan.resolved_storeys.as_deref().ok_or("missing storeys")?;
        while self.world.player_level() < level {
            let current = self.world.player_level();
            let f = s.floor(current).unwrap();
            let landing = s
                .stairs
                .iter()
                .filter(|st| st.lower.level == current && st.upper.level == current + 1)
                .filter_map(|st| {
                    Some((path(&self.world, f, st.lower.point)?.len(), st.lower.point))
                })
                .min()
                .ok_or("no public stair")?
                .1;
            self.go(f, landing)?;
            if !self.world.use_stairs(true) {
                return Err("blocked stair landing".into());
            }
            self.steps
                .push(at(self.world.player(), self.world.player_level()));
        }
        Ok(())
    }
}

fn site(
    region: &RegionalWorld,
    case: &str,
    wanted: Option<GuestAdornment>,
) -> VisitResult<(BuildingPlan, Point, i8)> {
    match case {
        "court" | "gallery" => {
            let level = i8::from(case == "gallery");
            region
                .motels()
                .iter()
                .filter(|b| level == 0 || b.gallery().is_some())
                .find(|b| {
                    wanted.is_none_or(|kind| {
                        guest_rooms(b.plan(), level).iter().any(|r| {
                            r.adornment.is_some_and(|(_, k)| k == kind)
                                && !b.initially_locked(at(r.entrance, level))
                                && !b.initially_locked(at(r.bath_door, level))
                        })
                    })
                })
                .map(|b| (b.plan().clone(), b.street, level))
        }
        "hotel" => region
            .first_corridor_hotel()
            .or_else(|| region.first_hotel())
            .map(|b| (b.plan().clone(), b.street, 6)),
        "dining" => region
            .first_hall_hotel(HallHotelProgram::Dining34)
            .map(|b| (b.plan().clone(), b.street, 1)),
        "compact" => region
            .first_hall_hotel(HallHotelProgram::Compact32)
            .map(|b| (b.plan().clone(), b.street, 1)),
        _ => return Err("choose court, gallery, hotel, dining or compact".into()),
    }
    .ok_or_else(|| format!("no registered {case}").into())
}
fn choose<'a>(
    world: &Sandbox,
    plan: &'a BuildingPlan,
    level: i8,
    wanted: Option<GuestAdornment>,
) -> VisitResult<&'a GuestRoom> {
    guest_rooms(plan, level)
        .iter()
        .filter(|r| {
            wanted.is_none_or(|k| r.adornment.is_some_and(|(_, v)| v == k))
                && !r.beds.is_empty()
                && !world.door_locked_at(at(r.entrance, level))
                && !world.door_locked_at(at(r.bath_door, level))
        })
        .min_by_key(|r| {
            (
                r.television.is_none(),
                r.adornment.is_none(),
                r.painting.is_none(),
                !r.has_lamp,
                r.wardrobe.is_none(),
                distance(world.player(), r.entrance),
                r.entrance,
            )
        })
        .ok_or_else(|| "no unlocked bedroom and bath".into())
}

fn visit(out: &Path, seed: u64, case: &str, wanted: Option<GuestAdornment>) -> VisitResult<Value> {
    let version = if case == "gallery" {
        GALLERY_MOTEL_REGION_GENERATOR_VERSION
    } else {
        LODGING_FURNITURE_REGION_GENERATOR_VERSION
    };
    let region = RegionalWorld::with_version(seed, version).ok_or("unavailable region")?;
    let (plan, street, level) = site(&region, case, wanted)?;
    let world = Sandbox::from_region_at(region, street).ok_or("unwalkable public street")?;
    if !matches!(
        world.tile(street).terrain,
        Terrain::Road | Terrain::Bridge | Terrain::Pavement
    ) {
        return Err(format!(
            "expected a public road at {street:?}, found {:?}",
            world.tile(street).terrain
        )
        .into());
    }
    let f = plan
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(level)
        .unwrap();
    let mut walk = Walk {
        world,
        steps: vec![at(street, 0)],
        doors: vec![],
    };
    walk.save(out, "street")?;
    let ground_floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    walk.go(ground_floor, plan.door)?;
    let counter =
        worldgen::furnishing::dressing::room_dressings(seed, version, &plan, ground_floor)
            .iter()
            .filter(|m| m.kind == worldgen::furnishing::dressing::DressingKind::Computer)
            .min_by_key(|m| distance(m.anchor, plan.door))
            .map(|m| m.anchor);
    if let Some(counter) = counter {
        let stand = venue_walk::adjacent(counter)
            .into_iter()
            .filter(|&p| {
                ground_floor.cell(p).is_some_and(|c| c.walkable())
                    && ground_floor.edge_between(p, counter).is_none()
            })
            .filter_map(|p| Some((path(&walk.world, ground_floor, p)?.len(), p)))
            .min()
            .ok_or("no working side at reception terminal")?
            .1;
        walk.go(ground_floor, stand)?;
        walk.save(out, "reception-desk")?;
    }
    walk.enter_floor(&plan, level)?;
    walk.save(out, "reception-or-landing")?;
    let room = choose(&walk.world, &plan, level, wanted)?;
    walk.go(f, room.outside)?;
    walk.save(out, "outside-suite")?;
    walk.go(f, room.entrance)?;
    if !walk.world.door_open_at(at(room.entrance, level)) {
        return Err("entry stayed closed".into());
    }
    if walk.world.interact(room.outside) != ActionResult::DoorClosed
        || walk.world.toggle_door_lock(room.outside) != Some(true)
    {
        return Err("room privacy latch failed".into());
    }
    walk.save(out, "private-room")?;
    let b = walk.world.to_json()?;
    walk.world = Sandbox::from_json(&b)?;
    if walk.world.to_json()? != b || !walk.world.door_locked_at(at(room.entrance, level)) {
        return Err("private door cold reload mismatch".into());
    }
    if walk.world.toggle_door_lock(room.outside) != Some(false) {
        return Err("room could not be unlocked from inside".into());
    }
    let bed = &room.beds[0];
    walk.go(f, bed.approach)?;
    walk.save(out, "bedside")?;
    if let Some((support, _)) = room.adornment {
        let direction = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(support.facing)];
        walk.go(
            f,
            Point::new(support.point.x + direction.0, support.point.y + direction.1),
        )?;
        walk.save(out, "guest-detail")?;
    }
    let mut controls = None;
    if let Some(tv) = room.television {
        let stand = venue_walk::adjacent(tv.slot.point)
            .into_iter()
            .filter(|&p| {
                f.cell(p).is_some_and(|c| c.walkable())
                    && f.edge_between(p, tv.slot.point).is_none()
            })
            .filter_map(|p| Some((path(&walk.world, f, p)?.len(), p)))
            .min()
            .ok_or("no operating side at TV")?
            .1;
        walk.go(f, stand)?;
        let address = at(tv.slot.point, level);
        if walk.world.television_in_reach() != Some(address) {
            return Err("fitted TV out of reach".into());
        }
        walk.save(out, "television-off")?;
        walk.world
            .control_television(TelevisionControl::Power)
            .ok_or("TV failed to switch on")?;
        walk.world
            .control_television(TelevisionControl::NextChannel)
            .ok_or("channel unavailable")?;
        let state = walk
            .world
            .control_television(TelevisionControl::SetVolume(0.6))
            .ok_or("volume unavailable")?;
        walk.save(out, "television-on")?;
        let bytes = walk.world.to_json()?;
        let mut replay = Sandbox::from_json(&bytes)?;
        for _ in 0..24 {
            if walk.world.to_json()? != replay.to_json()?
                || walk.world.television_state(address) != replay.television_state(address)
                || walk.world.audible_television() != replay.audible_television()
                || walk.world.inhabitants() != replay.inhabitants()
            {
                return Err("guest-room replay diverged".into());
            }
            walk.world.advance_inhabitants();
            replay.advance_inhabitants();
        }
        if walk.world.to_json()? != replay.to_json()? {
            return Err("final tick mismatch".into());
        }
        controls = Some(
            json!({"at":address,"channel":state.channel,"volume_bits":state.volume.to_bits(),"ticks_replayed":24}),
        );
    }
    walk.go(f, room.bath_approach)?;
    walk.go(f, room.bath_door)?;
    walk.save(out, "private-bath")?;
    Ok(
        json!({"version":version,"seed":seed,"property":case,"street":street,"reception_terminal":counter,"building":plan.id,"floor":level,
        "suite":room.entrance,"bath":room.bath_door,"bed":bed.head,"bed_approach":bed.approach,"beds":room.beds.len(),"occupied_bed_cells":room.beds.iter().map(|b|b.occupied().count()).collect::<Vec<_>>(), "style":format!("{:?}",room.style), "tv_support":room.television.map(|t|format!("{:?}",t.support)),
        "lamp":room.has_lamp,"painting":room.painting.is_some(),"wardrobe":room.wardrobe.is_some(),
        "decoration":room.adornment.map(|(_,d)|format!("{d:?}")),"bath_fixtures":room.bath.iter().map(|b| format!("{:?}",b.kind)).collect::<Vec<_>>(),
        "privacy_restored":true,"television":controls,"operated_doors":walk.doors,"path":walk.steps}),
    )
}
fn main() -> VisitResult<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [out, seed, case, detail @ ..] = args.as_slice() else {
        return Err(
            "usage: guest_room_visit OUT SEED court|gallery|hotel|dining|compact [tree|pottery|water]"
                .into(),
        );
    };
    let out = Path::new(out);
    fs::create_dir_all(out)?;
    let wanted = match detail {
        [] => None,
        [kind] if kind == "tree" => Some(GuestAdornment::MiniatureTree),
        [kind] if kind == "pottery" => Some(GuestAdornment::Pottery),
        [kind] if kind == "water" => Some(GuestAdornment::WaterSet),
        _ => return Err("choose tree, pottery or water for a surface detail".into()),
    };
    let result = visit(out, seed.parse()?, case, wanted)?;
    fs::write(out.join("visit.json"), serde_json::to_vec_pretty(&result)?)?;
    println!(
        "Visited {} at {}, floor {}, {} player positions.",
        case,
        result["building"],
        result["floor"],
        result["path"].as_array().unwrap().len()
    );
    Ok(())
}
