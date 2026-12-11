use bevy::prelude::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    time::SystemTime,
};
use worldgen::{
    BuildingKind, ChunkCoord, Feature, Point, RoomKind, Terrain,
    regional::RegionalWorld,
    storeys::{FloorCellKind, StairFlight, StoreyPosition, plan_building},
};

use super::{
    ActionResult, Expedition, begin_stair, capture_frame, explorer_elevation,
    finished_demo_capture, ground, interact, manhattan, restore, route, route_between,
    save_expedition, set_route,
};

const CAPTURES: [&str; 4] = [
    "01-ground-stair.png",
    "02-upper-floor.png",
    "03-restored-upstairs.png",
    "04-back-downstairs.png",
];

#[derive(Clone, Copy, Debug)]
enum Stage {
    Select,
    Enter,
    ApproachStairs,
    Climb,
    WalkUpstairs,
    SaveUpstairs,
    RevisitLanding,
    Descend,
    Verify,
    WaitForCaptures,
}

#[derive(Resource)]
pub(super) struct LoftDemo {
    stage: Stage,
    delay: f32,
    started: SystemTime,
    building: Option<Point>,
    stairs: Option<StairFlight>,
    focus: Option<Vec3>,
    upper_position: Option<StoreyPosition>,
    footprint_chunks: usize,
    upper_steps: usize,
    planned_floors: usize,
    views: Vec<Value>,
    workshop_only: bool,
    workshop: Option<WorkshopVisit>,
}

impl LoftDemo {
    pub(super) fn new(workshop_only: bool) -> Self {
        Self {
            stage: Stage::Select,
            delay: 2.0,
            started: SystemTime::now(),
            building: None,
            stairs: None,
            focus: None,
            upper_position: None,
            footprint_chunks: 0,
            upper_steps: 0,
            planned_floors: 0,
            views: Vec::new(),
            workshop_only,
            workshop: None,
        }
    }
}

struct WorkshopVisit {
    walk: VecDeque<Point>,
    storage: Point,
    ground_chunks: usize,
    ground_walkable: usize,
    loft_walkable: usize,
    portals: usize,
    opened: Vec<Point>,
}

pub(super) fn workshop_start(world: &RegionalWorld) -> Option<Point> {
    let center = world.spawn().chunk();
    let mut ids = BTreeSet::new();
    (-14..=14)
        .flat_map(|y| (-14..=14).map(move |x| ChunkCoord::new(center.x + x, center.y + y)))
        .flat_map(|chunk| world.buildings_in_chunk(chunk))
        .filter(|plan| plan.kind == BuildingKind::Workshop && ids.insert(plan.id))
        .filter_map(|plan| {
            let structure = plan.resolved_storeys.as_deref()?;
            let loft = *structure
                .stairs
                .iter()
                .find(|flight| flight.lower.level == 0)?;
            workshop_visit(plan.door, loft, structure)?;
            let start = [(0, -1), (0, 1), (-1, 0), (1, 0)]
                .into_iter()
                .find_map(|(dx, dy)| {
                    (1..=3)
                        .all(|step| {
                            let tile = world
                                .tile(Point::new(plan.door.x + dx * step, plan.door.y + dy * step));
                            tile.terrain != Terrain::Floor && tile.walkable()
                        })
                        .then_some(Point::new(plan.door.x + dx * 3, plan.door.y + dy * 3))
                })?;
            Some((manhattan(start, world.spawn()), start))
        })
        .min()
        .map(|(_, start)| start)
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<LoftDemo>>,
    mut expedition: ResMut<Expedition>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else { return };
    if let Stage::WaitForCaptures = demo.stage {
        if CAPTURES
            .iter()
            .all(|name| finished_demo_capture(&expedition.capture_dir.join(name), demo.started))
        {
            exit.write(AppExit::Success);
        } else {
            demo.delay -= time.delta_secs();
            if demo.delay <= 0.0 {
                eprintln!("The upstairs captures did not finish");
                exit.write(AppExit::error());
            }
        }
        return;
    }
    if !expedition.path.is_empty() || expedition.stair_motion.is_some() {
        return;
    }
    demo.delay -= time.delta_secs();
    if demo.delay > 0.0 {
        return;
    }
    if let Err(error) = take_stage(&mut commands, &mut expedition, &mut demo) {
        eprintln!("Storey demo failed at {:?}: {error}", demo.stage);
        exit.write(AppExit::error());
    }
}

fn take_stage(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut LoftDemo,
) -> Result<(), &'static str> {
    let current = position(expedition);
    let (next, delay) = match demo.stage {
        Stage::Select => {
            choose_building(expedition, demo)?;
            expedition.zoom = 1.15;
            expedition.status = "Approaching the selected multi-storey building.".into();
            (Stage::Enter, 0.2)
        }
        Stage::Enter => {
            let building = demo.building.ok_or("missing selected door")?;
            if interact(expedition, building) != ActionResult::DoorOpened
                || !set_route(expedition, building, false)
            {
                return Err("could not open and cross the selected entrance");
            }
            (Stage::ApproachStairs, 0.15)
        }
        Stage::ApproachStairs => {
            let lower = demo.stairs.ok_or("missing selected stairs")?.lower;
            if let Some(workshop) = &mut demo.workshop {
                if !workshop.walk.is_empty() {
                    traverse_workshop(expedition, workshop)?;
                    frame_building(expedition, demo);
                    demo.delay = 0.2;
                    return Ok(());
                }
                if workshop.opened.is_empty() || current != lower {
                    return Err("the workshop route missed an interior door or stair landing");
                }
            }
            expedition.status = "Walking to the ground-floor stair landing.".into();
            frame_building(expedition, demo);
            if !set_route(expedition, lower.point, false) {
                return Err("ground-floor landing could not be reached");
            }
            (Stage::Climb, 0.65)
        }
        Stage::Climb => {
            let stairs = demo.stairs.ok_or("missing selected stairs")?;
            if current != stairs.lower
                || expedition.world.stair_destination(true) != Some(stairs.upper)
            {
                return Err("the ground-floor route did not end at a valid stair landing");
            }
            shot(commands, expedition, demo, 0);
            (Stage::WalkUpstairs, 0.25)
        }
        Stage::WalkUpstairs => {
            let stairs = demo.stairs.ok_or("missing selected stairs")?;
            if !begin_stair(expedition, true) || position(expedition) != stairs.upper {
                return Err("could not climb the generated stairs");
            }
            frame_building(expedition, demo);
            (Stage::SaveUpstairs, 0.95)
        }
        Stage::SaveUpstairs if demo.upper_position.is_none() => {
            let stairs = demo.stairs.ok_or("missing selected stairs")?;
            let storeys = expedition
                .world
                .active_storeys()
                .ok_or("missing active building upstairs")?;
            let floor = storeys
                .floor(current.level)
                .ok_or("missing active upper floor plan")?;
            if !stairs.treads.iter().all(|&point| {
                floor.cell(point) == Some(FloorCellKind::Opening)
                    && !expedition.world.is_walkable(point)
            }) {
                return Err("the stairwell opening is not represented in collision");
            }
            shot(commands, expedition, demo, 1);
            let destination = floor
                .cells
                .iter()
                .filter(|cell| {
                    matches!(
                        cell.kind,
                        FloorCellKind::Room(RoomKind::Rest | RoomKind::Workshop)
                    )
                })
                .filter_map(|cell| {
                    let distance = manhattan(current.point, cell.point);
                    (distance >= 4 && expedition.world.is_walkable(cell.point))
                        .then_some((distance, cell.point))
                })
                .max()
                .map(|(_, point)| point)
                .ok_or("no reachable upper room target")?;
            let path = route(&expedition.world, destination, false)
                .ok_or("upper room could not be reached")?;
            demo.upper_steps = path.len();
            demo.upper_position = Some(StoreyPosition {
                point: destination,
                level: current.level,
            });
            expedition.step_cooldown = 0.22;
            expedition.path = path;
            expedition.status = "Walking through the upstairs rooms before saving.".into();
            (Stage::SaveUpstairs, 0.65)
        }
        Stage::SaveUpstairs => {
            if demo.upper_position != Some(current)
                || !save_expedition(expedition)
                || !restore(commands, expedition)
                || position(expedition) != current
                || !demo
                    .building
                    .is_some_and(|door| expedition.world.door_open(door))
                || demo.workshop.as_ref().is_some_and(|visit| {
                    visit
                        .opened
                        .iter()
                        .any(|&door| !expedition.world.door_open(door))
                })
                || expedition.world.active_storeys().map(|plan| plan.id) != demo.building
            {
                return Err("the saved upstairs position or entrance did not restore");
            }
            expedition.status = "Reloaded the same upstairs room and open doors.".into();
            frame_building(expedition, demo);
            (Stage::RevisitLanding, 1.0)
        }
        Stage::RevisitLanding => {
            shot(commands, expedition, demo, 2);
            (Stage::Descend, 0.28)
        }
        Stage::Descend if demo.stairs.map(|stairs| stairs.upper) != Some(current) => {
            let stairs = demo.stairs.ok_or("missing selected stairs")?;
            if !set_route(expedition, stairs.upper.point, false) {
                return Err("the upper landing could not be reached after reload");
            }
            (Stage::Descend, 0.25)
        }
        Stage::Descend => {
            if !begin_stair(expedition, false) {
                return Err("could not descend to the ground floor");
            }
            frame_building(expedition, demo);
            (Stage::Verify, 0.9)
        }
        Stage::Verify => {
            let stairs = demo.stairs.ok_or("missing selected stairs")?;
            if current != stairs.lower || demo.upper_steps < 4 {
                return Err("incomplete stair circuit");
            }
            shot(commands, expedition, demo, 3);
            let report = json!({
                "seed": expedition.world.seed(), "version": expedition.world.generation_version(),
                "building": demo.building, "footprintChunks": demo.footprint_chunks,
                "plannedFloors": demo.planned_floors, "lowerLanding": stairs.lower,
                "upperLanding": stairs.upper, "upperSteps": demo.upper_steps,
                "savedAndRestoredPosition": demo.upper_position, "finalPosition": current,
                "shaftBlocksWalking": true, "doorRestoredOpen": true, "views": demo.views,
                "workshop": demo.workshop.as_ref().map(|visit| json!({
                    "storage": visit.storage,
                    "groundChunksWalked": visit.ground_chunks,
                    "groundWalkableTiles": visit.ground_walkable,
                    "loftWalkableTiles": visit.loft_walkable,
                    "groundPortalsIncludingEntrance": visit.portals,
                    "openedInternalDoors": visit.opened,
                })),
            });
            fs::write(
                expedition.capture_dir.join("stairs-survey.json"),
                report.to_string(),
            )
            .map_err(|_| "could not write the storey report")?;
            (Stage::WaitForCaptures, 8.0)
        }
        Stage::WaitForCaptures => return Err("unexpected capture phase"),
    };
    demo.stage = next;
    demo.delay = delay;
    Ok(())
}

fn choose_building(expedition: &mut Expedition, demo: &mut LoftDemo) -> Result<(), &'static str> {
    let player = expedition.world.player();
    let center = player.chunk();
    let mut ids = BTreeSet::new();
    let radius = if demo.workshop_only { 5 } else { 2 };
    let mut candidates: Vec<_> = (-radius..=radius)
        .flat_map(|y| (-radius..=radius).map(move |x| ChunkCoord::new(center.x + x, center.y + y)))
        .flat_map(|coord| expedition.world.buildings_in_chunk(coord))
        .filter(|plan| {
            plan.storeys >= 2
                && (!demo.workshop_only || plan.kind == BuildingKind::Workshop)
                && ids.insert(plan.id)
        })
        .collect();
    candidates.sort_unstable_by_key(|plan| {
        let spans_chunks = plan
            .tiles
            .iter()
            .any(|point| point.chunk() != plan.id.chunk());
        (!spans_chunks, manhattan(player, plan.door), plan.id)
    });
    for building in candidates {
        let storeys = plan_building(&building);
        let Some(stair) = storeys
            .stairs
            .iter()
            .copied()
            .find(|flight| flight.lower.level == 0)
        else {
            continue;
        };
        let workshop = if demo.workshop_only {
            let Some(visit) = workshop_visit(building.door, stair, &storeys) else {
                continue;
            };
            Some(visit)
        } else {
            None
        };
        if let Some(path) = route(&expedition.world, building.door, true) {
            demo.workshop = workshop;
            demo.building = Some(building.id);
            demo.footprint_chunks = building
                .tiles
                .iter()
                .map(|point| point.chunk())
                .collect::<BTreeSet<_>>()
                .len();
            demo.planned_floors = storeys.above_ground_floors();
            let entrance = ground(building.door);
            let (min, max) = building
                .tiles
                .into_iter()
                .map(ground)
                .fold((entrance, entrance), |(min, max), tile| {
                    (min.min(tile), max.max(tile))
                });
            demo.focus = Some(min.midpoint(max));
            demo.stairs = Some(stair);
            expedition.path = path;
            return Ok(());
        }
    }
    Err("no reachable multi-storey building near the starting junction")
}

fn workshop_visit(
    door: Point,
    stair: StairFlight,
    plan: &worldgen::storeys::BuildingStoreys,
) -> Option<WorkshopVisit> {
    let ground = plan.floor(0)?;
    let loft = plan.floor(1)?;
    let walkable = |point| {
        ground.cell(point).is_some_and(FloorCellKind::walkable)
            && !ground.props.iter().any(|prop| prop.point == point)
    };
    for cell in &ground.cells {
        if cell.kind != FloorCellKind::Room(RoomKind::Storage) || !walkable(cell.point) {
            continue;
        }
        let storage = cell.point;
        let mut walk = route_between(door, storage, false, walkable)?;
        walk.extend(route_between(storage, stair.lower.point, false, walkable)?);
        let ground_chunks = std::iter::once(door)
            .chain(walk.iter().copied())
            .map(Point::chunk)
            .collect::<BTreeSet<_>>()
            .len();
        if ground_chunks > 1 {
            return Some(WorkshopVisit {
                walk,
                storage,
                ground_chunks,
                ground_walkable: ground.cells.iter().filter(|c| walkable(c.point)).count(),
                loft_walkable: loft
                    .cells
                    .iter()
                    .filter(|c| {
                        c.kind.walkable() && !loft.props.iter().any(|prop| prop.point == c.point)
                    })
                    .count(),
                portals: ground
                    .cells
                    .iter()
                    .filter(|c| c.kind == FloorCellKind::Door)
                    .count(),
                opened: Vec::new(),
            });
        }
    }
    None
}

fn traverse_workshop(
    expedition: &mut Expedition,
    visit: &mut WorkshopVisit,
) -> Result<(), &'static str> {
    if let Some(&door) = visit.walk.front()
        && !expedition.world.is_walkable(door)
    {
        if expedition.world.tile(door).feature != Some(Feature::Door)
            || interact(expedition, door) != ActionResult::DoorOpened
        {
            return Err("could not open an interior workshop door");
        }
        visit.opened.push(door);
    }
    let mut from = expedition.world.player();
    while let Some(&next) = visit.walk.front() {
        if manhattan(from, next) != 1 {
            return Err("the workshop walk diverged from the resolved room plan");
        }
        if !expedition.world.is_walkable(next) {
            break;
        }
        expedition.path.push_back(next);
        visit.walk.pop_front();
        from = next;
    }
    expedition.status =
        "Following the workshop's interior route through storage to the stairs.".into();
    Ok(())
}

fn frame_building(expedition: &mut Expedition, demo: &LoftDemo) {
    expedition.camera_focus = demo
        .focus
        .map(|focus| focus + Vec3::Y * explorer_elevation(&expedition.world));
}

fn position(expedition: &Expedition) -> StoreyPosition {
    StoreyPosition {
        point: expedition.world.player(),
        level: expedition.world.player_level(),
    }
}

fn shot(commands: &mut Commands, expedition: &Expedition, demo: &mut LoftDemo, index: usize) {
    let name = CAPTURES[index];
    capture_frame(commands, expedition, name);
    demo.views
        .push(json!({"image": name, "position": position(expedition)}));
}
