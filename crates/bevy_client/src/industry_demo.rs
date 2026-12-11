use bevy::prelude::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    time::SystemTime,
};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Feature, IndustrialSite, IndustryKind, IndustryTile,
    Point, PropRole, RoomKind, Terrain,
    regional::RegionalWorld,
    storeys::{
        BuildingStoreys, FloorCellKind, FloorPlan, StairFlight, StoreyPosition, plan_building,
    },
};

use super::{
    ActionResult, Expedition, Sandbox, begin_stair, capture_frame, explorer_elevation,
    finished_demo_capture, ground, interact, manhattan, restore, route_between, save_expedition,
};

const CAPTURES: [&str; 6] = [
    "01-industrial-arterial.png",
    "02-industrial-loading-yard.png",
    "03-industrial-work-hall.png",
    "04-industrial-restored-stockroom.png",
    "05-industrial-mezzanine.png",
    "06-industrial-personnel-exit.png",
];
const NEIGHBORS: [(i32, i32); 4] = [(-1, 0), (0, -1), (1, 0), (0, 1)];

#[derive(Clone, Copy, Debug)]
enum PathDomain {
    Yard,
    Interior,
    Threshold,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Drive,
    Park,
    Walk(StoreyPosition, PathDomain),
    Open(Point),
    CheckPallet,
    CheckStock,
    SaveReload,
    Stair(bool),
    CheckMezzanine,
    Frame(usize),
    Capture(usize),
}

struct Loft {
    stairs: StairFlight,
    destination: Point,
    uncovered_hall: Point,
    footprint_tiles: usize,
    opening_tiles: usize,
}

struct Visit {
    site: IndustrialSite,
    drive: VecDeque<Point>,
    dock_front: Point,
    personnel_inside: Point,
    personnel_outside: Point,
    pallet: Point,
    pallet_probe: Point,
    hall: Point,
    stock_probe: Point,
    stock: Point,
    stock_shelf: Point,
    structure: BuildingStoreys,
    building_kind: BuildingKind,
    checked_chunks: BTreeSet<ChunkCoord>,
    tile_counts: BTreeMap<String, usize>,
    loft: Option<Loft>,
}

#[derive(Resource)]
pub(super) struct IndustryDemo {
    visit: Visit,
    stages: VecDeque<Stage>,
    started: SystemTime,
    delay: f32,
    arrival: Option<StoreyPosition>,
    drive_steps: Vec<Point>,
    walk_segments: Vec<Value>,
    stair_steps: Vec<Value>,
    opened: Vec<StoreyPosition>,
    saved_doors: Vec<StoreyPosition>,
    views: Vec<Value>,
    yard_rejected_vehicles: bool,
    pallet_blocked: bool,
    stock_gate_blocked: bool,
    restored: Option<StoreyPosition>,
    mezzanine_checked: bool,
    waiting: bool,
}

impl IndustryDemo {
    pub(super) fn vehicle_facing(&self) -> Option<Quat> {
        let [dx, dy] = self.visit.site.forward;
        self.walk_segments
            .is_empty()
            .then(|| Quat::from_rotation_y((dx as f32).atan2(dy as f32)))
    }

    pub(super) fn build(seed: u64, kind: IndustryKind) -> Option<(Sandbox, Self)> {
        let mut selected = None;
        let world = Sandbox::new_region_at(seed, |region| {
            let visit = choose(region, kind)?;
            let start = visit.site.access;
            selected = Some(visit);
            Some(start)
        })?;
        let visit = selected?;
        let stages = script(&visit);
        let drive_steps = vec![visit.site.access];
        Some((
            world,
            Self {
                visit,
                stages,
                started: SystemTime::now(),
                delay: 0.8,
                arrival: None,
                drive_steps,
                walk_segments: Vec::new(),
                stair_steps: Vec::new(),
                opened: Vec::new(),
                saved_doors: Vec::new(),
                views: Vec::new(),
                yard_rejected_vehicles: false,
                pallet_blocked: false,
                stock_gate_blocked: false,
                restored: None,
                mezzanine_checked: false,
                waiting: false,
            },
        ))
    }
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<IndustryDemo>>,
    mut expedition: ResMut<Expedition>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else { return };
    if !expedition.path.is_empty() || expedition.stair_motion.is_some() {
        return;
    }
    demo.delay -= time.delta_secs();
    if demo.waiting {
        if CAPTURES.iter().enumerate().all(|(index, name)| {
            (index == 4 && demo.visit.loft.is_none())
                || finished_demo_capture(&expedition.capture_dir.join(name), demo.started)
        }) {
            exit.write(AppExit::Success);
        } else if demo.delay <= 0.0 {
            eprintln!("The industrial captures did not finish");
            exit.write(AppExit::error());
        }
        return;
    }
    if demo.delay > 0.0 {
        return;
    }
    if let Some(target) = demo.arrival.take()
        && position(&expedition.world) != target
    {
        eprintln!("Industrial visit did not reach {target:?}");
        exit.write(AppExit::error());
        return;
    }
    let stage = demo.stages.pop_front();
    let result = match stage {
        Some(stage) => take_stage(&mut commands, &mut expedition, &mut demo, stage),
        None => finish(&expedition, &mut demo),
    };
    if let Err(error) = result {
        eprintln!("Industrial visit failed at {stage:?}: {error}");
        exit.write(AppExit::error());
    }
}

fn take_stage(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut IndustryDemo,
    stage: Stage,
) -> Result<(), &'static str> {
    let visit = &mut demo.visit;
    let site = visit.site;
    let player = position(&expedition.world);
    demo.delay = match stage {
        Stage::Drive => {
            let next = visit.drive.pop_front().ok_or("missing driveway step")?;
            if demo.drive_steps.last() != Some(&player.point)
                || site.tile(next) != Some(IndustryTile::Drive)
                || !expedition.world.drive_step(next)
                || position(&expedition.world) != at_grade(next)
            {
                return Err("the vehicle could not follow the cardinal arterial-to-apron route");
            }
            demo.drive_steps.push(next);
            expedition.camera_focus = Some(ground(next).lerp(ground(site.apron), 0.28));
            if !visit.drive.is_empty() {
                demo.stages.push_front(Stage::Drive);
            }
            0.07
        }
        Stage::Park => {
            let yard = along(site.apron, site.forward, 1);
            if player != at_grade(site.apron)
                || site.tile(yard) != Some(IndustryTile::Yard)
                || !expedition.world.is_walkable(yard)
                || expedition.world.drive_step(yard)
                || position(&expedition.world) != player
            {
                return Err("the apron did not separate the driveable lane from the walking yard");
            }
            demo.yard_rejected_vehicles = true;
            0.15
        }
        Stage::Walk(target, domain) => {
            if player.level != target.level {
                return Err("the scheduled walk crossed levels without a stair");
            }
            let world = &expedition.world;
            let path = match domain {
                PathDomain::Yard => route_between(player.point, target.point, false, |point| {
                    yard_walkable(site, point) && world.is_walkable(point)
                }),
                PathDomain::Interior => indoor_path(&visit.structure, world, player, target.point),
                PathDomain::Threshold => (manhattan(player.point, target.point) == 1
                    && world.is_walkable(target.point))
                .then(|| VecDeque::from([target.point])),
            }
            .ok_or("the worker route was blocked")?;
            demo.walk_segments.push(json!({"from": player, "to": target, "steps": path.len(),
                "domain": format!("{domain:?}"), "chunkBoundarySteps": seam_steps(player.point, &path),
                "tiles": path,
            }));
            expedition.path = path;
            demo.arrival = Some(target);
            0.12
        }
        Stage::Open(door) => {
            if player.level != 0
                || manhattan(player.point, door) != 1
                || expedition.world.interaction_feature(door) != Some(Feature::Door)
                || interact(expedition, door) != ActionResult::DoorOpened
            {
                return Err("the worker could not open the planned door from its adjacent tile");
            }
            demo.opened.push(at_grade(door));
            0.15
        }
        Stage::CheckPallet => {
            if player != at_grade(visit.pallet_probe)
                || site.tile(visit.pallet) != Some(IndustryTile::Pallets)
                || !blocked_step(&mut expedition.world, player, visit.pallet)
            {
                return Err("the pallet did not block an ordinary cardinal step");
            }
            demo.pallet_blocked = true;
            0.15
        }
        Stage::CheckStock => {
            if player != at_grade(visit.stock_probe)
                || !expedition.world.door_open(site.loading_door)
                || expedition.world.door_open(site.id)
                || expedition.world.door_open(site.stockroom_door)
                || indoor_path(&visit.structure, &expedition.world, player, visit.stock).is_some()
                || !blocked_step(&mut expedition.world, player, site.stockroom_door)
            {
                return Err("the closed storage door did not seal stockroom access");
            }
            demo.stock_gate_blocked = true;
            0.15
        }
        Stage::SaveReload => {
            let before = expedition
                .world
                .to_json()
                .map_err(|_| "could not serialize industrial save")?;
            if player != at_grade(visit.stock)
                || expedition.world.active_interior() != Some(&visit.structure)
                || !demo.stock_gate_blocked
                || !save_expedition(expedition)
                || !restore(commands, expedition)
                || position(&expedition.world) != player
                || expedition.world.active_interior() != Some(&visit.structure)
                || expedition.world.to_json().ok().as_ref() != Some(&before)
                || !demo
                    .opened
                    .iter()
                    .all(|&door| expedition.world.door_open_at(door))
                || expedition.world.door_open(site.id)
                || expedition.world.is_walkable(visit.pallet)
                || !visit.checked_chunks.iter().all(|&coord| {
                    expedition
                        .world
                        .industrial_sites_in_chunk(coord)
                        .contains(&site)
                })
            {
                return Err(
                    "the saved stockroom, its open doors or the industrial plan changed after reload",
                );
            }
            demo.saved_doors.clone_from(&demo.opened);
            demo.restored = Some(player);
            0.40
        }
        Stage::Stair(ascending) => {
            let loft = visit.loft.as_ref().ok_or("missing fabrication mezzanine")?;
            let flight = loft.stairs;
            let (from, to) = if ascending {
                (flight.lower, flight.upper)
            } else {
                (flight.upper, flight.lower)
            };
            if player != from
                || !begin_stair(expedition, ascending)
                || position(&expedition.world) != to
            {
                return Err("the mezzanine stairs did not reach the expected landing");
            }
            demo.stair_steps.push(json!({"from": from, "to": to}));
            0.15
        }
        Stage::CheckMezzanine => {
            let loft = visit.loft.as_ref().ok_or("missing fabrication mezzanine")?;
            if player.point != loft.destination
                || player.level != loft.stairs.upper.level
                || expedition.world.is_walkable(loft.uncovered_hall)
                || loft
                    .stairs
                    .treads
                    .iter()
                    .any(|&point| expedition.world.is_walkable(point))
            {
                return Err(
                    "the partial mezzanine let the player walk over a stair opening or uncovered hall",
                );
            }
            demo.mezzanine_checked = true;
            0.12
        }
        Stage::Frame(index) => {
            let (focus, zoom, status) = match index {
                0 => (
                    ground(site.access).lerp(ground(site.apron), 0.35),
                    1.95,
                    "The regional arterial connects to the industrial driveway.",
                ),
                1 => (
                    ground(site.apron).lerp(ground(site.loading_door), 0.55),
                    1.72,
                    "The vehicle stopped at the apron. The loading entrance is across the yard.",
                ),
                2 => (
                    ground(player.point),
                    1.54,
                    "The loading door opens into the work hall.",
                ),
                3 => (
                    ground(player.point).lerp(ground(visit.hall), 0.33),
                    1.43,
                    "The stockroom and its open loading route survived reload.",
                ),
                4 => (
                    ground(player.point),
                    1.36,
                    "The fabrication mezzanine overlooks the open hall below.",
                ),
                _ => (
                    ground(player.point).lerp(ground(site.loading_door), 0.32),
                    1.55,
                    "The worker returned to the yard through the personnel entrance.",
                ),
            };
            expedition.camera_focus = Some(focus + Vec3::Y * explorer_elevation(&expedition.world));
            expedition.zoom = zoom;
            expedition.status = status.into();
            0.85
        }
        Stage::Capture(index) => {
            capture_frame(commands, expedition, CAPTURES[index]);
            demo.views.push(json!({"image": CAPTURES[index], "position": player, "cameraScale": expedition.camera_scale}));
            0.28
        }
    };
    Ok(())
}

fn script(visit: &Visit) -> VecDeque<Stage> {
    use PathDomain::{Interior, Threshold, Yard};
    use Stage::{Capture, Frame, Open, Walk};
    let site = visit.site;
    let mut stages = VecDeque::from([
        Frame(0),
        Capture(0),
        Stage::Drive,
        Stage::Park,
        Frame(1),
        Capture(1),
        Walk(at_grade(visit.pallet_probe), Yard),
        Stage::CheckPallet,
        Walk(at_grade(visit.dock_front), Yard),
        Open(site.loading_door),
        Walk(at_grade(site.loading_door), Threshold),
        Walk(at_grade(visit.hall), Interior),
        Frame(2),
        Capture(2),
        Walk(at_grade(visit.stock_probe), Interior),
        Stage::CheckStock,
        Open(site.stockroom_door),
        Walk(at_grade(visit.stock), Interior),
        Stage::SaveReload,
        Frame(3),
        Capture(3),
    ]);
    if let Some(loft) = &visit.loft {
        stages.extend([
            Walk(loft.stairs.lower, Interior),
            Stage::Stair(true),
            Walk(
                StoreyPosition {
                    point: loft.destination,
                    level: loft.stairs.upper.level,
                },
                Interior,
            ),
            Stage::CheckMezzanine,
            Frame(4),
            Capture(4),
            Walk(loft.stairs.upper, Interior),
            Stage::Stair(false),
        ]);
    }
    stages.extend([
        Walk(at_grade(visit.personnel_inside), Interior),
        Open(site.id),
        Walk(at_grade(site.id), Threshold),
        Walk(at_grade(visit.personnel_outside), Threshold),
        Frame(5),
        Capture(5),
    ]);
    stages
}

fn finish(expedition: &Expedition, demo: &mut IndustryDemo) -> Result<(), &'static str> {
    let world = &expedition.world;
    let visit = &demo.visit;
    let site = visit.site;
    if position(world) != at_grade(visit.personnel_outside)
        || world.active_interior().is_some()
        || !world.door_open(site.id)
        || !demo.yard_rejected_vehicles
        || !demo.pallet_blocked
        || !demo.stock_gate_blocked
        || demo.restored != Some(at_grade(visit.stock))
        || demo.drive_steps.last() != Some(&site.apron)
        || demo.saved_doors != [at_grade(site.loading_door), at_grade(site.stockroom_door)]
        || demo.mezzanine_checked != visit.loft.is_some()
        || demo.stair_steps.len() != 2 * usize::from(visit.loft.is_some())
        || demo.views.len() != 5 + usize::from(visit.loft.is_some())
    {
        return Err("the staged visit did not leave through the separate personnel entrance");
    }
    let report = json!({
        "seed": world.seed(), "version": world.generation_version(),
        "site": site.id, "kind": format!("{:?}", site.kind),
        "buildingKind": format!("{:?}", visit.building_kind),
        "bounds": {"min": site.min, "max": site.max}, "forward": site.forward,
        "arterialStart": at_grade(site.access), "apron": at_grade(site.apron),
        "loadingDoor": at_grade(site.loading_door), "stockroomDoor": at_grade(site.stockroom_door),
        "personnelDoor": at_grade(site.id), "finalPosition": position(world),
        "driveRoute": demo.drive_steps, "driveSteps": demo.drive_steps.len() - 1,
        "yardRejectedVehicles": demo.yard_rejected_vehicles,
        "blockedPallet": {"position": at_grade(visit.pallet), "from": at_grade(visit.pallet_probe), "cardinalStepBlocked": demo.pallet_blocked},
        "stockroomDoorBlockedBeforeOpening": demo.stock_gate_blocked,
        "stockroomShelf": at_grade(visit.stock_shelf),
        "savedAndRestoredPosition": demo.restored, "saveBytesRoundTrip": true,
        "openedDoorsRestored": demo.saved_doors, "openedDoorsAtExit": demo.opened,
        "tileCounts": visit.tile_counts, "verifiedSiteChunks": visit.checked_chunks,
        "walkingSegments": demo.walk_segments, "stairTransitions": demo.stair_steps,
        "mezzanine": visit.loft.as_ref().map(|loft| json!({
            "storey": loft.stairs.upper.level, "footprintTiles": loft.footprint_tiles,
            "openingTiles": loft.opening_tiles, "uncoveredHall": loft.uncovered_hall,
            "upperSupportVerified": demo.mezzanine_checked,
        })),
        "views": demo.views,
    });
    fs::write(
        expedition.capture_dir.join("industry-survey.json"),
        report.to_string(),
    )
    .map_err(|_| "could not write industry-survey.json")?;
    demo.waiting = true;
    demo.delay = 10.0;
    Ok(())
}

fn position(world: &Sandbox) -> StoreyPosition {
    StoreyPosition {
        point: world.player(),
        level: world.player_level(),
    }
}

fn at_grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn along(point: Point, [x, y]: [i32; 2], distance: i32) -> Point {
    Point::new(point.x + x * distance, point.y + y * distance)
}

fn blocked_step(world: &mut Sandbox, from: StoreyPosition, target: Point) -> bool {
    manhattan(from.point, target) == 1
        && !world.is_walkable(target)
        && !world.step(target.x - from.point.x, target.y - from.point.y)
        && position(world) == from
}

fn seam_steps(start: Point, path: &VecDeque<Point>) -> usize {
    let mut previous = start.chunk();
    path.iter()
        .filter(|point| {
            let next = point.chunk();
            std::mem::replace(&mut previous, next) != next
        })
        .count()
}

fn choose(world: &RegionalWorld, kind: IndustryKind) -> Option<Visit> {
    let mut sites: Vec<_> = world
        .industrial_sites()
        .iter()
        .copied()
        .filter(|site| site.kind == kind)
        .collect();
    sites.sort_unstable_by_key(|site| (manhattan(world.spawn(), site.access), site.id));
    let mut fallback = None;
    for site in sites.into_iter().take(16) {
        let Some(visit) = select(world, site) else {
            continue;
        };
        if site.forward[0] < 0 || site.forward[1] < 0 {
            return Some(visit);
        }
        if fallback.is_none() {
            fallback = Some(visit);
        }
    }
    fallback
}

fn select(world: &RegionalWorld, site: IndustrialSite) -> Option<Visit> {
    let driveway = drive_path(world, site)?;
    let dock_front = along(site.loading_door, site.forward, -1);
    let personnel_inside = along(site.id, site.forward, 1);
    let personnel_outside = along(site.id, site.forward, -1);
    if site.id == site.loading_door
        || site.id == site.stockroom_door
        || site.loading_door == site.stockroom_door
        || site.tile(along(site.apron, site.forward, 1)) != Some(IndustryTile::Yard)
        || [dock_front, personnel_outside]
            .into_iter()
            .any(|point| !yard_walkable(site, point))
    {
        return None;
    }
    let plan = site.plan();
    let structure = plan_building(&plan);
    let floor = structure.floor(0)?;
    if [site.loading_door, site.stockroom_door, site.id]
        .into_iter()
        .any(|door| floor.cell(door) != Some(FloorCellKind::Door))
        || !clear(floor, personnel_inside, &[])
    {
        return None;
    }
    let hall_role = match site.kind {
        IndustryKind::Warehouse => RoomKind::Storage,
        IndustryKind::Fabrication => RoomKind::Workshop,
    };
    let hall_region = reachable(floor, site.loading_door, &[]);
    let hall = floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Room(hall_role))
        .map(|cell| cell.point)
        .filter(|point| hall_region.contains(point))
        .min_by_key(|&point| {
            (
                manhattan(point, site.loading_door).abs_diff(7),
                manhattan(point, site.stockroom_door),
                point,
            )
        })?;
    let stock_probe = NEIGHBORS
        .into_iter()
        .map(|(x, y)| Point::new(site.stockroom_door.x + x, site.stockroom_door.y + y))
        .find(|&point| clear(floor, point, &[]) && hall_region.contains(&point))?;
    let (stock, stock_shelf) = stock_visit(floor, stock_probe, site.stockroom_door)?;
    route_between(stock, personnel_inside, false, |point| {
        clear(floor, point, &[site.stockroom_door])
    })?;

    let mut pallets: Vec<_> = site
        .tiles()
        .filter(|(_, role)| *role == IndustryTile::Pallets)
        .flat_map(|(pallet, _)| {
            NEIGHBORS
                .into_iter()
                .map(move |(x, y)| (pallet, Point::new(pallet.x + x, pallet.y + y)))
        })
        .filter(|(_, point)| yard_walkable(site, *point))
        .collect();
    pallets.sort_unstable_by_key(|&(pallet, point)| {
        (
            manhattan(site.apron, point) + manhattan(point, dock_front),
            pallet,
            point,
        )
    });
    let outside = |point| yard_walkable(site, point) && world.tile(point).walkable();
    let (pallet, pallet_probe) = pallets.into_iter().find(|&(_, point)| {
        route_between(site.apron, point, false, outside).is_some()
            && route_between(point, dock_front, false, outside).is_some()
    })?;
    let loft = if site.kind == IndustryKind::Fabrication {
        Some(loft_visit(
            &structure,
            stock,
            site.stockroom_door,
            personnel_inside,
        )?)
    } else {
        None
    };
    let (checked_chunks, tile_counts) = chunks(world, site, &plan)?;
    Some(Visit {
        site,
        drive: driveway,
        dock_front,
        personnel_inside,
        personnel_outside,
        pallet,
        pallet_probe,
        hall,
        stock_probe,
        stock,
        stock_shelf,
        structure,
        building_kind: plan.kind,
        checked_chunks,
        tile_counts,
        loft,
    })
}

fn drive_path(world: &RegionalWorld, site: IndustrialSite) -> Option<VecDeque<Point>> {
    let drivable = |point| {
        let tile = world.tile(point);
        matches!(tile.terrain, Terrain::Road | Terrain::Bridge) && tile.walkable()
    };
    if !drivable(site.access) || site.tile(site.apron) != Some(IndustryTile::Drive) {
        return None;
    }
    let drive = route_between(site.access, site.apron, false, |point| {
        site.tile(point) == Some(IndustryTile::Drive) && drivable(point)
    })?;
    (!drive.is_empty()).then_some(drive)
}

fn yard_walkable(site: IndustrialSite, point: Point) -> bool {
    matches!(
        site.tile(point),
        Some(IndustryTile::Yard | IndustryTile::Drive)
    )
}

fn indoor_path(
    structure: &BuildingStoreys,
    world: &Sandbox,
    start: StoreyPosition,
    target: Point,
) -> Option<VecDeque<Point>> {
    let floor = structure.floor(start.level)?;
    route_between(start.point, target, false, |point| {
        floor.cell(point).is_some() && world.is_walkable(point)
    })
}

fn clear(floor: &FloorPlan, point: Point, open: &[Point]) -> bool {
    (matches!(floor.cell(point), Some(FloorCellKind::Room(_)))
        || (floor.cell(point) == Some(FloorCellKind::Door) && open.contains(&point)))
        && !floor.props.iter().any(|prop| prop.point == point)
}

fn reachable(floor: &FloorPlan, start: Point, open: &[Point]) -> BTreeSet<Point> {
    let mut found = BTreeSet::from([start]);
    let mut pending = VecDeque::from([start]);
    while let Some(point) = pending.pop_front() {
        for (dx, dy) in NEIGHBORS {
            let next = Point::new(point.x + dx, point.y + dy);
            if clear(floor, next, open) && found.insert(next) {
                pending.push_back(next);
            }
        }
    }
    found
}

fn stock_visit(floor: &FloorPlan, outside: Point, gate: Point) -> Option<(Point, Point)> {
    let storage = Some(FloorCellKind::Room(RoomKind::Storage));
    let closed = reachable(floor, outside, &[]);
    let opened = reachable(floor, outside, &[gate]);
    let inside: BTreeSet<_> = opened
        .difference(&closed)
        .copied()
        .filter(|&point| floor.cell(point) == storage)
        .collect();
    let shelves: Vec<_> = floor
        .props
        .iter()
        .filter(|prop| {
            prop.role == PropRole::Shelf
                && floor.cell(prop.point) == storage
                && NEIGHBORS.into_iter().any(|(dx, dy)| {
                    inside.contains(&Point::new(prop.point.x + dx, prop.point.y + dy))
                })
        })
        .map(|prop| prop.point)
        .collect();
    inside
        .into_iter()
        .flat_map(|point| shelves.iter().copied().map(move |shelf| (point, shelf)))
        .min_by_key(|&(point, shelf)| (manhattan(point, shelf), manhattan(point, gate), point))
}

fn loft_visit(
    structure: &BuildingStoreys,
    from: Point,
    stock_gate: Point,
    exit: Point,
) -> Option<Loft> {
    let stairs = *structure
        .stairs
        .iter()
        .find(|flight| flight.lower.level == 0 && flight.upper.level == 1)?;
    let lower = structure.floor(0)?;
    let upper = structure.floor(1)?;
    route_between(from, stairs.lower.point, false, |p| {
        clear(lower, p, &[stock_gate])
    })?;
    route_between(stairs.lower.point, exit, false, |p| {
        clear(lower, p, &[stock_gate])
    })?;
    if stairs
        .treads
        .iter()
        .any(|&p| upper.cell(p) != Some(FloorCellKind::Opening))
    {
        return None;
    }
    let uncovered_hall = lower
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Room(RoomKind::Workshop))
        .map(|cell| cell.point)
        .filter(|&p| upper.cell(p).is_none())
        .min_by_key(|&p| (manhattan(stairs.upper.point, p), p))?;
    let destination = upper
        .cells
        .iter()
        .map(|cell| cell.point)
        .filter(|&p| {
            clear(upper, p, &[])
                && route_between(stairs.upper.point, p, false, |q| clear(upper, q, &[])).is_some()
        })
        .max_by_key(|&p| (manhattan(stairs.upper.point, p), p))?;
    (destination != stairs.upper.point).then_some(Loft {
        stairs,
        destination,
        uncovered_hall,
        footprint_tiles: upper.cells.len(),
        opening_tiles: upper
            .cells
            .iter()
            .filter(|cell| cell.kind == FloorCellKind::Opening)
            .count(),
    })
}

fn chunks(
    world: &RegionalWorld,
    site: IndustrialSite,
    plan: &BuildingPlan,
) -> Option<(BTreeSet<ChunkCoord>, BTreeMap<String, usize>)> {
    let mut by_chunk: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let mut counts = BTreeMap::new();
    for (point, role) in site.tiles() {
        by_chunk
            .entry(point.chunk())
            .or_default()
            .push((point, role));
        *counts.entry(format!("{role:?}")).or_default() += 1;
    }
    if by_chunk.len() < 2 {
        return None;
    }
    for (&coord, points) in &by_chunk {
        let sampled = world
            .industrial_sites_in_chunk(coord)
            .into_iter()
            .find(|&candidate| candidate == site)?;
        let streamed = world.chunk(coord);
        if points.iter().any(|&(point, role)| {
            sampled.tile(point) != Some(role) || streamed.tile(point) != Some(world.tile(point))
        }) {
            return None;
        }
        if plan.tiles.iter().any(|p| p.chunk() == coord)
            && !world.buildings_in_chunk(coord).contains(plan)
        {
            return None;
        }
    }
    Some((by_chunk.into_keys().collect(), counts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{PropSlot, storeys::FloorCell};

    #[test]
    fn warehouse_hall_storage_does_not_count_as_stockroom_access() {
        let at = |x| Point::new(x, -1);
        let mut floor = FloorPlan {
            edges: Vec::new(),
            level: 0,
            cells: (-3..=3)
                .map(|x| FloorCell {
                    point: at(x),
                    kind: if x == 0 {
                        FloorCellKind::Door
                    } else {
                        FloorCellKind::Room(RoomKind::Storage)
                    },
                })
                .collect(),
            props: [-3, 3]
                .map(|x| PropSlot {
                    point: at(x),
                    role: PropRole::Shelf,
                    facing: 0,
                })
                .to_vec(),
        };
        assert_eq!(stock_visit(&floor, at(-1), at(0)), Some((at(2), at(3))));
        floor.cells[3].kind = FloorCellKind::Room(RoomKind::Storage);
        assert!(stock_visit(&floor, at(-1), at(0)).is_none());
    }
}
