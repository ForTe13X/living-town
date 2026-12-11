use bevy::prelude::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    time::SystemTime,
};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Feature, Point, PropRole, RoomKind, Terrain,
    region::SettlementKind,
    regional::RegionalWorld,
    storeys::{BuildingStoreys, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

use super::{
    ActionResult, Expedition, Sandbox, begin_stair, capture_frame, explorer_elevation,
    finished_demo_capture, ground, interact, manhattan, restore, route, route_between,
    save_expedition, set_route,
};

const CAPTURES: [&str; 4] = [
    "01-cellar-frontage.png",
    "02-grade-stair-opening.png",
    "03-restored-cellar-storage.png",
    "04-returned-to-sidewalk.png",
];
const WINDOW_RADIUS: i32 = 6;

#[derive(Clone, Copy, Debug)]
enum Frame {
    Arrival,
    StairOpening,
    RestoredStorage,
    Return,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Frame(Frame),
    Walk(StoreyPosition, bool),
    Open(StoreyPosition),
    CheckEntrance,
    CheckGrade,
    Stair(bool),
    CheckCellar,
    OpenStorage,
    SaveReload,
    Shot(usize),
}

struct Visit {
    start: Point,
    entry: Point,
    kind: BuildingKind,
    stairs: StairFlight,
    ground_doors: Vec<Point>,
    storage_door: StoreyPosition,
    storage: StoreyPosition,
    outside_cellar: Point,
    structure: BuildingStoreys,
    ground_focus: Vec3,
    cellar_focus: Vec3,
    fit: Value,
}

#[derive(Resource)]
pub(super) struct CellarDemo {
    visit: Visit,
    stages: VecDeque<Stage>,
    arrival: Option<(StoreyPosition, bool)>,
    delay: f32,
    started: SystemTime,
    opened: Vec<StoreyPosition>,
    snapshots: Vec<Value>,
    reloaded: Option<StoreyPosition>,
    walking_steps: usize,
    cellar_steps: usize,
    cellar_seams: usize,
    waiting: bool,
}

impl CellarDemo {
    pub(super) fn build(seed: u64) -> Option<(Sandbox, Self)> {
        let mut selected = None;
        let sandbox = Sandbox::new_region_at(seed, |world| {
            let visit = choose(world)?;
            let start = visit.start;
            selected = Some(visit);
            Some(start)
        })?;
        let visit = selected?;
        let stages = script(&visit);
        Some((
            sandbox,
            Self {
                visit,
                stages,
                arrival: None,
                delay: 0.8,
                started: SystemTime::now(),
                opened: Vec::new(),
                snapshots: Vec::new(),
                reloaded: None,
                walking_steps: 0,
                cellar_steps: 0,
                cellar_seams: 0,
                waiting: false,
            },
        ))
    }
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<CellarDemo>>,
    mut expedition: ResMut<Expedition>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else { return };
    if !expedition.path.is_empty() || expedition.stair_motion.is_some() {
        return;
    }
    demo.delay -= time.delta_secs();
    if demo.waiting {
        if CAPTURES
            .iter()
            .all(|name| finished_demo_capture(&expedition.capture_dir.join(name), demo.started))
        {
            exit.write(AppExit::Success);
        } else if demo.delay <= 0.0 {
            eprintln!("The cellar captures did not finish");
            exit.write(AppExit::error());
        }
        return;
    }
    if demo.delay > 0.0 {
        return;
    }
    if let Some((target, adjacent)) = demo.arrival.take() {
        let current = position(&expedition.world);
        if current.level != target.level
            || manhattan(current.point, target.point) != u32::from(adjacent)
        {
            eprintln!("Cellar visit reached {current:?} while walking to {target:?}");
            exit.write(AppExit::error());
            return;
        }
    }
    let stage = demo.stages.pop_front();
    let result = match stage {
        Some(stage) => take_stage(&mut commands, &mut expedition, &mut demo, stage),
        None => finish(&expedition, &mut demo),
    };
    if let Err(error) = result {
        eprintln!("Cellar visit failed at {stage:?}: {error}");
        exit.write(AppExit::error());
    }
}

fn take_stage(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut CellarDemo,
    stage: Stage,
) -> Result<(), &'static str> {
    let visit = &demo.visit;
    let current = position(&expedition.world);
    demo.delay = match stage {
        Stage::Frame(frame) => {
            let (focus, zoom, status) = match frame {
                Frame::Arrival | Frame::Return => (
                    visit.ground_focus.lerp(ground(visit.start), 0.35),
                    1.34,
                    if matches!(frame, Frame::Arrival) {
                        "The basement stair is reached through this street entrance."
                    } else {
                        "Returned to the same sidewalk after climbing out of the cellar."
                    },
                ),
                Frame::StairOpening => (
                    ground(visit.stairs.upper.point).lerp(ground(visit.stairs.lower.point), 0.42),
                    0.91,
                    "The ground-floor stair opening blocks walking across its treads.",
                ),
                Frame::RestoredStorage => (
                    visit.cellar_focus.lerp(ground(visit.storage.point), 0.30),
                    0.88,
                    "Reloaded the furnished cellar with its storage door still open.",
                ),
            };
            expedition.camera_focus = Some(focus + Vec3::Y * explorer_elevation(&expedition.world));
            expedition.zoom = zoom;
            expedition.status = status.into();
            0.85
        }
        Stage::Walk(target, adjacent) => {
            if current.level != target.level || !set_route(expedition, target.point, adjacent) {
                return Err("the scheduled walk is unreachable");
            }
            demo.arrival = Some((target, adjacent));
            demo.walking_steps += expedition.path.len();
            if current.level == -1 {
                demo.cellar_steps += expedition.path.len();
                demo.cellar_seams +=
                    chunk_crossings(current.point, expedition.path.iter().copied());
            }
            0.12
        }
        Stage::Open(door) => {
            open(expedition, current, door)?;
            demo.opened.push(door);
            0.15
        }
        Stage::CheckEntrance => {
            if current != grade(visit.entry)
                || expedition.world.stair_destination(false).is_some()
                || expedition.world.active_storeys() != Some(&visit.structure)
            {
                return Err("descent must require the dedicated grade landing");
            }
            0.10
        }
        Stage::CheckGrade => {
            let floor = expedition
                .world
                .active_storeys()
                .and_then(|plan| plan.floor(0));
            if current != visit.stairs.upper
                || expedition.world.stair_destination(false) != Some(visit.stairs.lower)
                || visit.stairs.treads.iter().any(|&tread| {
                    floor.and_then(|floor| floor.cell(tread)) != Some(FloorCellKind::Opening)
                        || expedition.world.is_walkable(tread)
                })
                || !expedition.world.is_walkable(visit.outside_cellar)
            {
                return Err("grade support disagrees with the cellar stair or foundation");
            }
            0.10
        }
        Stage::Stair(ascending) => {
            let (from, to) = if ascending {
                (visit.stairs.lower, visit.stairs.upper)
            } else {
                (visit.stairs.upper, visit.stairs.lower)
            };
            if current != from
                || !begin_stair(expedition, ascending)
                || position(&expedition.world) != to
            {
                return Err("the cellar stair did not make the expected signed transition");
            }
            0.15
        }
        Stage::CheckCellar => {
            if current != visit.stairs.lower
                || expedition.world.active_storeys() != Some(&visit.structure)
                || expedition.world.is_walkable(visit.outside_cellar)
                || expedition.world.door_open_at(visit.storage_door)
                || expedition.world.is_walkable(visit.storage_door.point)
                || route(&expedition.world, visit.storage.point, false).is_some()
            {
                return Err(
                    "the cellar provided support outside its floor or an unlocked storage route",
                );
            }
            0.10
        }
        Stage::OpenStorage => {
            let door = visit.storage_door;
            if current.level != -1
                || manhattan(current.point, door.point) != 1
                || expedition.world.step(
                    door.point.x - current.point.x,
                    door.point.y - current.point.y,
                )
                || position(&expedition.world) != current
            {
                return Err("the closed storage door did not prevent a cardinal step");
            }
            open(expedition, current, door)?;
            if !expedition.world.is_walkable(door.point)
                || route(&expedition.world, visit.storage.point, false).is_none()
            {
                return Err("opening the cellar door did not unlock storage access");
            }
            demo.opened.push(door);
            0.15
        }
        Stage::SaveReload => {
            if current != visit.storage
                || !save_expedition(expedition)
                || !restore(commands, expedition)
                || position(&expedition.world) != current
                || expedition.world.active_storeys() != Some(&visit.structure)
                || !demo
                    .opened
                    .iter()
                    .all(|&door| expedition.world.door_open_at(door))
                || !expedition.world.is_walkable(visit.storage_door.point)
                || expedition.world.is_walkable(visit.outside_cellar)
            {
                return Err(
                    "reloading did not restore the cellar position, structure, door or support",
                );
            }
            demo.reloaded = Some(current);
            0.40
        }
        Stage::Shot(index) => {
            capture_frame(commands, expedition, CAPTURES[index]);
            demo.snapshots
                .push(json!({"image": CAPTURES[index], "position": current}));
            0.30
        }
    };
    Ok(())
}

fn open(
    expedition: &mut Expedition,
    current: StoreyPosition,
    door: StoreyPosition,
) -> Result<(), &'static str> {
    if current.level != door.level
        || manhattan(current.point, door.point) != 1
        || expedition.world.interaction_feature(door.point) != Some(Feature::Door)
        || interact(expedition, door.point) != ActionResult::DoorOpened
    {
        return Err("the planned door could not be opened from its adjoining tile");
    }
    Ok(())
}

fn finish(expedition: &Expedition, demo: &mut CellarDemo) -> Result<(), &'static str> {
    let world = &expedition.world;
    let visit = &demo.visit;
    let current = position(world);
    if current != grade(visit.start)
        || !matches!(
            world.tile(current.point).terrain,
            Terrain::Road | Terrain::Pavement
        )
        || world.active_interior().is_some()
        || world.stair_destination(true).is_some()
        || world.stair_destination(false).is_some()
        || demo.reloaded != Some(visit.storage)
        || demo.cellar_steps == 0
        || demo.snapshots.len() != CAPTURES.len()
    {
        return Err("the cellar round trip did not return to the original street tile");
    }
    let report = json!({
        "seed": world.seed(),
        "version": world.generation_version(),
        "building": visit.structure.id,
        "buildingKind": format!("{:?}", visit.kind),
        "start": grade(visit.start),
        "streetTerrain": world.tile(visit.start).terrain,
        "entrance": grade(visit.entry),
        "gradeLanding": visit.stairs.upper,
        "cellarLanding": visit.stairs.lower,
        "blockedGradeTreads": visit.stairs.treads.map(grade),
        "gradeSupportedPointWithoutCellarSupport": visit.outside_cellar,
        "unsupportedCellarPosition": StoreyPosition { point: visit.outside_cellar, level: -1 },
        "storageDoor": visit.storage_door,
        "storageRoom": "Storage",
        "closedDoorBlockedStep": true,
        "descentRequiresGradeLanding": true,
        "openedDoorsRestored": demo.opened,
        "savedAndRestoredPosition": demo.reloaded,
        "finalPosition": current,
        "walkingSteps": demo.walking_steps,
        "cellarSteps": demo.cellar_steps,
        "cellarChunkBoundarySteps": demo.cellar_seams,
        "fit": visit.fit,
        "views": demo.snapshots,
    });
    fs::write(
        expedition.capture_dir.join("cellar-survey.json"),
        report.to_string(),
    )
    .map_err(|_| "could not write the cellar survey")?;
    demo.waiting = true;
    demo.delay = 10.0;
    Ok(())
}

fn script(visit: &Visit) -> VecDeque<Stage> {
    use Stage::*;
    let entrance = grade(visit.entry);
    let mut stages = VecDeque::from([
        Frame(self::Frame::Arrival),
        Shot(0),
        Walk(entrance, true),
        Open(entrance),
        Walk(entrance, false),
        CheckEntrance,
    ]);
    for &door in &visit.ground_doors {
        stages.extend([Walk(grade(door), true), Open(grade(door))]);
    }
    stages.extend([
        Walk(visit.stairs.upper, false),
        CheckGrade,
        Frame(self::Frame::StairOpening),
        Shot(1),
        Stair(false),
        CheckCellar,
        Walk(visit.storage_door, true),
        OpenStorage,
        Walk(visit.storage, false),
        SaveReload,
        Frame(self::Frame::RestoredStorage),
        Shot(2),
        Walk(visit.stairs.lower, false),
        Stair(true),
        Walk(grade(visit.start), false),
        Frame(self::Frame::Return),
        Shot(3),
    ]);
    stages
}

fn position(world: &Sandbox) -> StoreyPosition {
    StoreyPosition {
        point: world.player(),
        level: world.player_level(),
    }
}

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn chunk_crossings(start: Point, points: impl IntoIterator<Item = Point>) -> usize {
    let mut chunk = start.chunk();
    points
        .into_iter()
        .filter(|point| {
            let previous = std::mem::replace(&mut chunk, point.chunk());
            previous != chunk
        })
        .count()
}

fn choose(world: &RegionalWorld) -> Option<Visit> {
    let metro = world.spawn();
    let mut towns: Vec<_> = world
        .atlas()
        .settlements()
        .iter()
        .filter(|site| site.kind == SettlementKind::Town)
        .map(|site| (manhattan(metro, site.center), site.id, site.center))
        .collect();
    towns.sort_unstable();
    let probes = std::iter::once(metro).chain(towns.into_iter().take(6).map(|(_, _, point)| point));
    let mut seen = BTreeSet::new();
    let mut best = None;
    for probe in probes {
        let center = probe.chunk();
        let mut plans = Vec::new();
        for y in center.y - WINDOW_RADIUS..=center.y + WINDOW_RADIUS {
            for x in center.x - WINDOW_RADIUS..=center.x + WINDOW_RADIUS {
                plans.extend(
                    world
                        .buildings_in_chunk(ChunkCoord::new(x, y))
                        .into_iter()
                        .filter(|plan| {
                            plan.resolved_storeys
                                .as_ref()
                                .and_then(|s| s.floor(-1))
                                .is_some()
                                && seen.insert(plan.id)
                        }),
                );
            }
        }
        plans.sort_unstable_by_key(|plan| (manhattan(probe, plan.door), plan.id));
        for plan in plans {
            let Some((rank, visit)) = select(world, plan) else {
                continue;
            };
            if rank == 2 {
                return Some(visit);
            }
            if best.as_ref().is_none_or(|(previous, _)| rank > *previous) {
                best = Some((rank, visit));
            }
        }
    }
    best.map(|(_, visit)| visit)
}

fn select(world: &RegionalWorld, plan: BuildingPlan) -> Option<(u8, Visit)> {
    let structure = plan.resolved_storeys.as_deref()?;
    let floor = structure.floor(0)?;
    let cellar = structure.floor(-1)?;
    let stairs = *structure
        .stairs
        .iter()
        .find(|flight| flight.upper.level == 0 && flight.lower.level == -1)?;
    let sample = world.atlas().sample(plan.door)?;
    let settlement = sample.settlement?;
    let start = street_approach(world, plan.door)?;
    if stairs.upper.point == plan.door
        || stairs
            .treads
            .iter()
            .any(|&p| floor.cell(p) != Some(FloorCellKind::Opening))
    {
        return None;
    }
    let outside_cellar = floor
        .cells
        .iter()
        .map(|cell| cell.point)
        .filter(|&point| clear(floor, point, &[]) && cellar.cell(point).is_none())
        .min_by_key(|&point| (manhattan(stairs.lower.point, point), point))?;
    let doors: Vec<_> = floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Door)
        .map(|cell| cell.point)
        .collect();
    let ground_path = route_between(plan.door, stairs.upper.point, false, |p| {
        clear(floor, p, &doors)
    })?;
    let ground_doors = ground_path
        .iter()
        .copied()
        .filter(|&p| p != plan.door && doors.contains(&p))
        .collect();
    let storage = storage_route(cellar, stairs.lower.point)?;
    let cellar_chunks: BTreeSet<_> = cellar.cells.iter().map(|cell| cell.point.chunk()).collect();
    let grade_chunks: BTreeSet<_> = plan.tiles.iter().map(|point| point.chunk()).collect();
    if !verified_chunks(world, &plan, settlement.id, &grade_chunks)
        || !cellar_chunks.is_subset(&grade_chunks)
    {
        return None;
    }
    let fit = json!({
        "settlement": settlement.id,
        "settlementKind": format!("{:?}", settlement.kind),
        "landUse": format!("{:?}", sample.land_use),
        "detachedHouseFamily": plan.detached_family.map(|family| format!("{family:?}")),
        "gradeFootprintTiles": plan.tiles.len(),
        "cellarFootprintTiles": cellar.cells.len(),
        "cellarWalkableRoomTiles": cellar.cells.iter().filter(|cell| clear(cellar, cell.point, &[])).count(),
        "storageRoomTiles": cellar.cells.iter().filter(|cell| cell.kind == FloorCellKind::Room(RoomKind::Storage)).count(),
        "storageShelf": StoreyPosition { point: storage.shelf, level: -1 },
        "verifiedGradeChunks": grade_chunks,
        "cellarFootprintChunks": cellar_chunks,
    });
    let rank = if storage.crosses_chunk {
        2
    } else {
        u8::from(cellar_chunks.len() > 1)
    };
    Some((
        rank,
        Visit {
            start,
            entry: plan.door,
            kind: plan.kind,
            stairs,
            ground_doors,
            storage_door: StoreyPosition {
                point: storage.door,
                level: -1,
            },
            storage: StoreyPosition {
                point: storage.target,
                level: -1,
            },
            outside_cellar,
            ground_focus: footprint_center(plan.tiles.iter().copied(), plan.door),
            cellar_focus: footprint_center(
                cellar.cells.iter().map(|cell| cell.point),
                stairs.lower.point,
            ),
            structure: structure.clone(),
            fit,
        },
    ))
}

struct StorageRoute {
    door: Point,
    target: Point,
    shelf: Point,
    crosses_chunk: bool,
}

fn storage_route(floor: &FloorPlan, landing: Point) -> Option<StorageRoute> {
    let mut best = None;
    for shelf in floor.props.iter().filter(|prop| {
        prop.role == PropRole::Shelf
            && floor.cell(prop.point) == Some(FloorCellKind::Room(RoomKind::Storage))
    }) {
        for door in floor
            .cells
            .iter()
            .filter(|cell| cell.kind == FloorCellKind::Door)
        {
            if route_between(landing, door.point, true, |p| clear(floor, p, &[])).is_none() {
                continue;
            }
            for target in floor.cells.iter().filter(|cell| {
                cell.kind == FloorCellKind::Room(RoomKind::Storage)
                    && manhattan(cell.point, shelf.point) <= 2
                    && clear(floor, cell.point, &[])
            }) {
                if route_between(landing, target.point, false, |p| clear(floor, p, &[])).is_some() {
                    continue;
                }
                let Some(path) = route_between(landing, target.point, false, |p| {
                    clear(floor, p, &[door.point])
                }) else {
                    continue;
                };
                let crosses_chunk = chunk_crossings(landing, path.iter().copied()) > 0;
                let rank = (
                    crosses_chunk,
                    path.len(),
                    door.point,
                    target.point,
                    shelf.point,
                );
                if best.as_ref().is_none_or(|(prior, _)| rank > *prior) {
                    best = Some((
                        rank,
                        StorageRoute {
                            door: door.point,
                            target: target.point,
                            shelf: shelf.point,
                            crosses_chunk,
                        },
                    ));
                }
            }
        }
    }
    best.map(|(_, route)| route)
}

fn verified_chunks(
    world: &RegionalWorld,
    plan: &BuildingPlan,
    settlement: u32,
    chunks: &BTreeSet<ChunkCoord>,
) -> bool {
    chunks.iter().all(|&coord| {
        let stream = world.chunk(coord);
        world
            .buildings_in_chunk(coord)
            .iter()
            .any(|candidate| candidate == plan)
            && plan
                .tiles
                .iter()
                .filter(|point| point.chunk() == coord)
                .all(|&tile| {
                    let direct = world.tile(tile);
                    direct.terrain == Terrain::Floor
                        && stream.tile(tile) == Some(direct)
                        && world.atlas().sample(tile).is_some_and(|sample| {
                            !sample.water
                                && sample
                                    .settlement
                                    .is_some_and(|owner| owner.id == settlement)
                        })
                })
    })
}

fn street_approach(world: &RegionalWorld, door: Point) -> Option<Point> {
    [(0, -1), (0, 1), (-1, 0), (1, 0)]
        .into_iter()
        .find_map(|(x, y)| {
            (1..=12)
                .map(|distance| {
                    let point = Point::new(door.x + distance * x, door.y + distance * y);
                    (point, world.tile(point))
                })
                .take_while(|(_, tile)| tile.terrain != Terrain::Floor && tile.walkable())
                .find_map(|(point, tile)| {
                    matches!(tile.terrain, Terrain::Road | Terrain::Pavement).then_some(point)
                })
        })
}

fn footprint_center(points: impl IntoIterator<Item = Point>, anchor: Point) -> Vec3 {
    let anchor = ground(anchor);
    let (min, max) = points
        .into_iter()
        .map(ground)
        .fold((anchor, anchor), |(min, max), point| {
            (min.min(point), max.max(point))
        });
    min.midpoint(max)
}

fn clear(floor: &FloorPlan, point: Point, open: &[Point]) -> bool {
    (matches!(floor.cell(point), Some(FloorCellKind::Room(_)))
        || (floor.cell(point) == Some(FloorCellKind::Door) && open.contains(&point)))
        && floor.props.iter().all(|prop| prop.point != point)
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{PropSlot, storeys::FloorCell};

    #[test]
    fn furnished_storage_route_requires_a_portal_and_can_cross_a_signed_chunk_seam() {
        let at = |x| Point::new(x, -1);
        let mut cellar = FloorPlan {
            edges: Vec::new(),
            level: -1,
            cells: (-3..=3)
                .map(|x| FloorCell {
                    point: at(x),
                    kind: match x {
                        ..=-1 => FloorCellKind::Room(RoomKind::Circulation),
                        0 => FloorCellKind::Door,
                        _ => FloorCellKind::Room(RoomKind::Storage),
                    },
                })
                .collect(),
            props: vec![PropSlot {
                point: at(3),
                role: PropRole::Shelf,
                facing: 0,
            }],
        };
        let access = storage_route(&cellar, at(-3)).unwrap();
        assert_eq!(access.door, at(0));
        assert_eq!(access.target, at(2));
        assert_eq!(access.shelf, at(3));
        assert!(access.crosses_chunk);
        cellar.cells[3].kind = FloorCellKind::Room(RoomKind::Circulation);
        assert!(storage_route(&cellar, at(-3)).is_none());
    }
}
