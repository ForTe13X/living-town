//! A native walk from a public road through an estate's common yard and work buildings.

use bevy::prelude::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    time::SystemTime,
};
use worldgen::{
    Feature, Point, PropRole, PropSlot, RoomKind, Terrain,
    regional::{EmploymentEstate, EstateBuilding, EstateBuildingKind, EstateTile, RegionalWorld},
    storeys::{FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

use super::{
    ActionResult, ActiveKit, Expedition, Sandbox, begin_stair, capture_frame, explorer_elevation,
    finished_demo_capture, ground, interact, manhattan, resident_zoom, restore, route_between,
    save_expedition,
};

const CAPTURES: [&str; 8] = [
    "01-estate-public-road.png",
    "02-estate-parking-and-loading.png",
    "03-estate-warehouse-stock.png",
    "04-estate-warehouse-mezzanine.png",
    "05-estate-workshop.png",
    "06-estate-restored-office.png",
    "07-estate-independent-entrances.png",
    "08-estate-back-on-public-road.png",
];

#[derive(Clone, Copy, Debug)]
struct Gate {
    approach: StoreyPosition,
    door: StoreyPosition,
}

struct Destination {
    at: StoreyPosition,
    room: RoomKind,
    fixture: PropSlot,
    gates: Vec<Gate>,
}

struct BuildingVisit {
    building: EstateBuilding,
    outside: Point,
    room: Destination,
    grade: FloorPlan,
}

struct Mezzanine {
    flight: StairFlight,
    upper: FloorPlan,
    room: Destination,
}

struct Visit {
    site: EmploymentEstate,
    buildings: [BuildingVisit; 3],
    loading: Gate,
    mezzanine: Mezzanine,
}

#[derive(Clone, Copy, Debug)]
enum WalkArea {
    Outside,
    Building(usize),
    Threshold,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Walk(StoreyPosition, WalkArea),
    Open(Gate),
    CheckStock,
    Stair(bool),
    Observe(usize, bool),
    SaveReload,
    Frame(usize),
    Capture(usize),
}

fn at_grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn position(world: &Sandbox) -> StoreyPosition {
    StoreyPosition {
        point: world.player(),
        level: world.player_level(),
    }
}

fn roadside(tile: Terrain) -> bool {
    matches!(tile, Terrain::Road | Terrain::Bridge)
}

fn grounds(site: EmploymentEstate, point: Point) -> bool {
    matches!(
        site.tile(point),
        Some(EstateTile::Drive | EstateTile::Yard | EstateTile::Parking | EstateTile::Walk)
    )
}

fn outside(building: EstateBuilding, door: Point) -> Point {
    Point::new(door.x - building.forward[0], door.y - building.forward[1])
}

fn clear(floor: &FloorPlan, point: Point, door_open: impl Fn(Point) -> bool) -> bool {
    floor.cell(point).is_some_and(|cell| {
        matches!(cell, FloorCellKind::Room(_)) || cell == FloorCellKind::Door && door_open(point)
    }) && floor.props.iter().all(|prop| prop.point != point)
}

fn destination(
    floor: &FloorPlan,
    from: Point,
    prefer: &[(RoomKind, PropRole)],
    must_cross: Option<Point>,
) -> Option<Destination> {
    let at = |point| StoreyPosition {
        point,
        level: floor.level,
    };
    for &(room, role) in prefer {
        let mut targets: Vec<_> = floor
            .props
            .iter()
            .filter(|prop| {
                prop.role == role && floor.cell(prop.point) == Some(FloorCellKind::Room(room))
            })
            .flat_map(|&fixture| {
                let point = fixture.point;
                [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .into_iter()
                    .map(move |(dx, dy)| (Point::new(point.x + dx, point.y + dy), fixture))
            })
            .filter(|&(point, _)| {
                floor.cell(point) == Some(FloorCellKind::Room(room))
                    && clear(floor, point, |_| true)
            })
            .collect();
        targets.sort_unstable_by_key(|&(point, fixture)| {
            (manhattan(point, from), point, fixture.point)
        });
        for (point, fixture) in targets {
            if let Some(stock) = must_cross
                && route_between(from, point, false, |step| {
                    clear(floor, step, |door| door != stock)
                })
                .is_some()
            {
                continue;
            }
            let Some(path) = route_between(from, point, false, |step| clear(floor, step, |_| true))
            else {
                continue;
            };
            let gates = std::iter::once(from)
                .chain(path.iter().copied())
                .zip(path.iter().copied())
                .filter_map(|(approach, door)| {
                    (floor.cell(door) == Some(FloorCellKind::Door)).then_some(Gate {
                        approach: at(approach),
                        door: at(door),
                    })
                })
                .collect();
            return Some(Destination {
                at: at(point),
                room,
                fixture,
                gates,
            });
        }
    }
    None
}

impl Visit {
    fn from_site(world: &RegionalWorld, site: EmploymentEstate) -> Option<Self> {
        if ![site.junction, site.access]
            .into_iter()
            .all(|point| roadside(world.tile(point).terrain))
            || site.tile(site.parking) != Some(EstateTile::Parking)
            || site.tile(site.apron) != Some(EstateTile::Yard)
        {
            return None;
        }
        route_between(site.junction, site.access, false, |point| {
            roadside(world.tile(point).terrain)
        })?;
        let yard_path = |from, to| {
            route_between(from, to, false, |point| {
                (grounds(site, point) || point == site.access) && world.tile(point).walkable()
            })
        };
        yard_path(site.access, site.parking)?;
        yard_path(site.parking, site.apron)?;
        let roster = [
            EstateBuildingKind::Warehouse,
            EstateBuildingKind::Workshop,
            EstateBuildingKind::Office,
        ];
        let mut visits = Vec::new();
        let mut mezzanine = None;
        let mut loading = None;
        for kind in roster {
            let building = *site
                .buildings
                .iter()
                .find(|building| building.kind == kind)?;
            let plan = building.plan();
            let storeys = plan.resolved_storeys.as_deref()?;
            let grade = storeys.floor(0)?;
            let approach = outside(building, building.id);
            if grade.cell(building.id) != Some(FloorCellKind::Door) {
                return None;
            }
            yard_path(site.apron, approach)?;
            let room = match kind {
                EstateBuildingKind::Warehouse => {
                    let door = building.loading_door?;
                    let before = outside(building, door);
                    if grade.cell(door) != Some(FloorCellKind::Door) {
                        return None;
                    }
                    yard_path(site.apron, before)?;
                    loading = Some(Gate {
                        approach: at_grade(before),
                        door: at_grade(door),
                    });
                    let flight = *storeys
                        .stairs
                        .iter()
                        .find(|stairs| stairs.lower.level == 0)?;
                    let upper = storeys.floor(flight.upper.level)?.clone();
                    let upper_room = destination(
                        &upper,
                        flight.upper.point,
                        &[
                            (RoomKind::Staff, PropRole::Counter),
                            (RoomKind::Staff, PropRole::Table),
                            (RoomKind::Storage, PropRole::Shelf),
                        ],
                        None,
                    )?;
                    mezzanine = Some(Mezzanine {
                        flight,
                        upper,
                        room: upper_room,
                    });
                    destination(
                        grade,
                        building.id,
                        &[(RoomKind::Storage, PropRole::Shelf)],
                        building.stockroom_door,
                    )?
                }
                EstateBuildingKind::Workshop => destination(
                    grade,
                    building.id,
                    &[
                        (RoomKind::Workshop, PropRole::Counter),
                        (RoomKind::Workshop, PropRole::Table),
                        (RoomKind::Storage, PropRole::Shelf),
                    ],
                    None,
                )?,
                EstateBuildingKind::Office => destination(
                    grade,
                    building.id,
                    &[
                        (RoomKind::Staff, PropRole::Counter),
                        (RoomKind::Staff, PropRole::Shelf),
                        (RoomKind::Meeting, PropRole::Table),
                    ],
                    None,
                )?,
            };
            visits.push(BuildingVisit {
                building,
                outside: approach,
                room,
                grade: grade.clone(),
            });
        }
        let buildings: [BuildingVisit; 3] = visits.try_into().ok()?;
        let mezzanine = mezzanine?;
        let open_grade: BTreeSet<_> = buildings[0]
            .room
            .gates
            .iter()
            .map(|gate| gate.door.point)
            .chain([buildings[0].building.id])
            .collect();
        route_between(
            buildings[0].room.at.point,
            mezzanine.flight.lower.point,
            false,
            |point| {
                clear(&buildings[0].grade, point, |door| {
                    open_grade.contains(&door)
                })
            },
        )?;
        Some(Self {
            site,
            buildings,
            loading: loading?,
            mezzanine,
        })
    }

    fn choose(world: &RegionalWorld) -> Option<Self> {
        let mut estates = world.employment_estates().to_vec();
        estates.sort_unstable_by_key(|site| {
            let [dx, dy] = site.forward;
            (
                dx + dy > 0,
                manhattan(world.spawn(), site.junction),
                site.id,
            )
        });
        estates
            .into_iter()
            .find_map(|site| Self::from_site(world, site))
    }
}

#[derive(Resource)]
pub(super) struct EstateDemo {
    visit: Visit,
    stages: VecDeque<Stage>,
    started: SystemTime,
    delay: f32,
    arrival: Option<StoreyPosition>,
    opened: Vec<StoreyPosition>,
    door_catalog: Vec<StoreyPosition>,
    observed: Vec<Value>,
    walks: Vec<Value>,
    frames: Vec<Value>,
    stair_trips: Vec<[StoreyPosition; 2]>,
    restored: Option<StoreyPosition>,
    stock_blocked: bool,
    waiting: bool,
}

impl EstateDemo {
    pub(super) fn build(seed: u64) -> Option<(Sandbox, Self)> {
        let mut visit = None;
        let world = Sandbox::new_region_at(seed, |region| {
            let selected = Visit::choose(region)?;
            let start = selected.site.junction;
            visit = Some(selected);
            Some(start)
        })?;
        let visit = visit?;
        let stages = script(&visit);
        let door_catalog = visit
            .buildings
            .iter()
            .flat_map(|home| {
                home.grade.cells.iter().filter_map(|cell| {
                    (cell.kind == FloorCellKind::Door).then_some(at_grade(cell.point))
                })
            })
            .chain(visit.mezzanine.upper.cells.iter().filter_map(|cell| {
                (cell.kind == FloorCellKind::Door).then_some(StoreyPosition {
                    point: cell.point,
                    level: visit.mezzanine.upper.level,
                })
            }))
            .collect();
        Some((
            world,
            Self {
                visit,
                stages,
                started: SystemTime::now(),
                delay: 0.65,
                arrival: None,
                opened: Vec::new(),
                door_catalog,
                observed: Vec::new(),
                walks: Vec::new(),
                frames: Vec::new(),
                stair_trips: Vec::new(),
                restored: None,
                stock_blocked: false,
                waiting: false,
            },
        ))
    }
}

fn script(visit: &Visit) -> VecDeque<Stage> {
    use Stage::{Capture, Frame, Observe, Open, Walk};
    let outdoor = |point| Walk(at_grade(point), WalkArea::Outside);
    let threshold = |point| Walk(at_grade(point), WalkArea::Threshold);
    let site = visit.site;
    let mut stages = VecDeque::new();
    stages.extend(site.road_approach().into_iter().skip(1).map(outdoor));
    stages.extend([
        Frame(0),
        Capture(0),
        outdoor(site.parking),
        outdoor(visit.loading.approach.point),
        Open(visit.loading),
        Frame(1),
        Capture(1),
        outdoor(site.apron),
    ]);
    for (index, entry) in visit.buildings.iter().enumerate() {
        let mobility = WalkArea::Building(index);
        stages.extend([
            outdoor(entry.outside),
            Open(Gate {
                approach: at_grade(entry.outside),
                door: at_grade(entry.building.id),
            }),
            threshold(entry.building.id),
        ]);
        for &gate in &entry.room.gates {
            stages.push_back(Walk(gate.approach, mobility));
            if index == 0 && entry.building.stockroom_door == Some(gate.door.point) {
                stages.push_back(Stage::CheckStock);
            }
            stages.push_back(Open(gate));
        }
        stages.extend([Walk(entry.room.at, mobility), Observe(index, false)]);
        if index == 0 {
            stages.extend([
                Frame(2),
                Capture(2),
                Walk(visit.mezzanine.flight.lower, mobility),
                Stage::Stair(true),
            ]);
            for &gate in &visit.mezzanine.room.gates {
                stages.extend([Walk(gate.approach, mobility), Open(gate)]);
            }
            stages.extend([
                Walk(visit.mezzanine.room.at, mobility),
                Observe(0, true),
                Frame(3),
                Capture(3),
                Walk(visit.mezzanine.flight.upper, mobility),
                Stage::Stair(false),
            ]);
        } else if index == 1 {
            stages.extend([Frame(4), Capture(4)]);
        } else {
            stages.extend([Stage::SaveReload, Frame(5), Capture(5)]);
        }
        stages.extend([
            Walk(at_grade(entry.building.id), mobility),
            threshold(entry.outside),
        ]);
    }
    stages.extend([
        outdoor(site.apron),
        Frame(6),
        Capture(6),
        outdoor(site.access),
        Frame(7),
        Capture(7),
    ]);
    let road = site.road_approach();
    stages.extend(road.into_iter().rev().skip(1).map(outdoor));
    stages
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    estate: Option<ResMut<EstateDemo>>,
    kit: Res<ActiveKit>,
    mut expedition: ResMut<Expedition>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = estate else { return };
    if !expedition.path.is_empty() || expedition.stair_motion.is_some() {
        return;
    }
    demo.delay -= time.delta_secs();
    if demo.waiting {
        if CAPTURES
            .iter()
            .all(|image| finished_demo_capture(&expedition.capture_dir.join(image), demo.started))
        {
            exit.write(AppExit::Success);
        } else if demo.delay <= 0.0 {
            eprintln!("The estate captures did not finish");
            exit.write(AppExit::error());
        }
        return;
    }
    if demo.delay > 0.0 {
        return;
    }
    if let Some(target) = demo.arrival.take()
        && target != position(&expedition.world)
    {
        eprintln!("Employment estate walk did not reach {target:?}");
        exit.write(AppExit::error());
        return;
    }
    let stage = demo.stages.pop_front();
    let result = match stage {
        Some(stage) => take_stage(&mut commands, &mut expedition, &mut demo, stage),
        None => finish(&expedition, &mut demo, kit.0.name()),
    };
    if let Err(error) = result {
        eprintln!("Employment estate failed at {stage:?}: {error}");
        exit.write(AppExit::error());
    }
}

fn take_stage(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut EstateDemo,
    stage: Stage,
) -> Result<(), &'static str> {
    let site = demo.visit.site;
    let current = position(&expedition.world);
    demo.delay = match stage {
        Stage::Walk(target, scope) => {
            if current.level != target.level {
                return Err("walk attempted to change floors");
            }
            let world = &expedition.world;
            let path = match scope {
                WalkArea::Outside => route_between(current.point, target.point, false, |point| {
                    (grounds(site, point) || roadside(world.tile(point).terrain))
                        && world.is_walkable(point)
                }),
                WalkArea::Building(index) => {
                    let floor = if current.level == 0 {
                        &demo.visit.buildings[index].grade
                    } else {
                        &demo.visit.mezzanine.upper
                    };
                    route_between(current.point, target.point, false, |point| {
                        floor.cell(point).is_some() && world.is_walkable(point)
                    })
                }
                WalkArea::Threshold => (manhattan(current.point, target.point) == 1
                    && world.is_walkable(target.point))
                .then(|| VecDeque::from([target.point])),
            }
            .ok_or("the planned estate walk is blocked")?;
            let seam = std::iter::once(current.point)
                .chain(path.iter().copied())
                .zip(path.iter().copied())
                .filter(|(a, b)| a.chunk() != b.chunk())
                .count();
            demo.walks.push(
                json!({"from":current, "to":target, "scope":format!("{scope:?}"),
                "tiles":path, "chunkBoundarySteps":seam}),
            );
            expedition.path = path;
            expedition.camera_focus = None;
            demo.arrival = Some(target);
            0.12
        }
        Stage::Open(gate) => {
            let door = gate.door;
            let world = &expedition.world;
            if current != gate.approach
                || current.level != door.level
                || manhattan(current.point, door.point) != 1
                || world.door_open_at(door)
                || world.is_walkable(door.point)
                || world.interaction_feature(door.point) != Some(Feature::Door)
                || !demo.door_catalog.contains(&door)
            {
                return Err("an expected independent gate was not closed at its approach");
            }
            let others: Vec<_> = demo
                .door_catalog
                .iter()
                .filter(|&&other| other != door)
                .map(|&other| (other, world.door_open_at(other)))
                .collect();
            if interact(expedition, door.point) != ActionResult::DoorOpened
                || !expedition.world.door_open_at(door)
                || others
                    .iter()
                    .any(|&(other, open)| expedition.world.door_open_at(other) != open)
            {
                return Err("operating one door changed another building or room gate");
            }
            demo.opened.push(door);
            0.18
        }
        Stage::CheckStock => {
            let home = &demo.visit.buildings[0];
            let gate = home
                .building
                .stockroom_door
                .ok_or("no independent warehouse stockroom")?;
            let world = &expedition.world;
            if world.is_walkable(gate)
                || world.door_open(gate)
                || route_between(current.point, home.room.at.point, false, |point| {
                    home.grade.cell(point).is_some() && world.is_walkable(point)
                })
                .is_some()
            {
                return Err("the warehouse stockroom was reachable before opening its door");
            }
            demo.stock_blocked = true;
            0.1
        }
        Stage::Stair(up) => {
            let stair = demo.visit.mezzanine.flight;
            let (from, to) = if up {
                (stair.lower, stair.upper)
            } else {
                (stair.upper, stair.lower)
            };
            if current != from || !begin_stair(expedition, up) || position(&expedition.world) != to
            {
                return Err("the warehouse mezzanine stair transition failed");
            }
            demo.stair_trips.push([from, to]);
            0.18
        }
        Stage::Observe(index, upper) => {
            let home = &demo.visit.buildings[index];
            let target = if upper {
                &demo.visit.mezzanine.room
            } else {
                &home.room
            };
            let active = expedition.world.active_interior();
            if current != target.at
                || active.is_none_or(|building| {
                    building.id != home.building.id
                        || building
                            .floor(current.level)
                            .and_then(|floor| floor.cell(current.point))
                            != Some(FloorCellKind::Room(target.room))
                })
                || expedition.world.is_walkable(target.fixture.point)
            {
                return Err("the visit did not reach a furnished working room with solid fixtures");
            }
            demo.observed.push(json!({"building":home.building.id, "kind":format!("{:?}",home.building.kind),
                "room":format!("{:?}",target.room), "position":current, "fixture":target.fixture.point,
                "fixtureRole":format!("{:?}",target.fixture.role)}));
            0.1
        }
        Stage::SaveReload => {
            let before = expedition
                .world
                .to_json()
                .map_err(|_| "cannot serialize estate checkpoint")?;
            if !save_expedition(expedition)
                || !restore(commands, expedition)
                || position(&expedition.world) != current
                || !expedition
                    .world
                    .to_json()
                    .is_ok_and(|after| after == before)
                || demo
                    .opened
                    .iter()
                    .any(|&door| !expedition.world.door_open_at(door))
            {
                return Err("the estate checkpoint did not restore byte-identical state");
            }
            demo.restored = Some(current);
            0.40
        }
        Stage::Frame(index) => {
            frame(expedition, &demo.visit, index);
            0.85
        }
        Stage::Capture(index) => {
            capture_frame(commands, expedition, CAPTURES[index]);
            demo.frames
                .push(json!({"image":CAPTURES[index], "position":current}));
            0.26
        }
    };
    Ok(())
}

fn frame(expedition: &mut Expedition, visit: &Visit, index: usize) {
    let site = visit.site;
    let spot = ground(expedition.world.player());
    let mass = ground(site.min).midpoint(ground(site.max));
    let center = |entry: &BuildingVisit| {
        let (min, max) = entry.building.bounds();
        ground(min).midpoint(ground(max))
    };
    let [warehouse, workshop, office] = &visit.buildings;
    let (focus, zoom, caption) = match index {
        0 => (
            ground(site.access).lerp(ground(site.apron), 0.46),
            3.5,
            "The estate branches from an existing public road.",
        ),
        1 => (
            ground(site.apron).lerp(mass, 0.34),
            4.15,
            "Marked parking and the common yard serve independent loading and personnel entrances.",
        ),
        2 => (
            center(warehouse).lerp(spot, 0.13),
            1.30,
            "The warehouse stockroom has its own locked approach and cargo shelves.",
        ),
        3 => (
            ground(visit.mezzanine.flight.upper.point).lerp(spot, 0.41),
            1.13,
            "The stair rises to the inset mezzanine, with separate working and storage rooms.",
        ),
        4 => (
            center(workshop).lerp(spot, 0.10),
            1.15,
            "The workshop opens separately onto the same yard.",
        ),
        5 => (
            center(office).lerp(spot, 0.14),
            1.13,
            "The save restored the office position and the door states across the estate.",
        ),
        6 => (
            mass.lerp(ground(site.apron), 0.34),
            3.45,
            "The warehouse, workshop and office share the yard and retain separate doors.",
        ),
        _ => (
            ground(site.access).lerp(ground(site.apron), 0.46),
            3.50,
            "The same driveway returns to the public road.",
        ),
    };
    let focus = focus + Vec3::Y * explorer_elevation(&expedition.world);
    expedition.zoom = resident_zoom(expedition.world.player(), focus, zoom);
    expedition.camera_focus = Some(focus);
    expedition.status = caption.into();
}

fn finish(expedition: &Expedition, demo: &mut EstateDemo, kit: &str) -> Result<(), &'static str> {
    let world = &expedition.world;
    let site = demo.visit.site;
    if position(world) != at_grade(site.junction)
        || world.active_interior().is_some()
        || !roadside(world.tile(site.junction).terrain)
        || demo.observed.len() != 4
        || demo.stair_trips.len() != 2
        || demo.restored.is_none()
        || !demo.stock_blocked
        || demo.frames.len() != CAPTURES.len()
        || demo
            .door_catalog
            .iter()
            .any(|door| world.door_open_at(*door) != demo.opened.contains(door))
    {
        return Err("the estate round trip did not preserve the observed entries and checkpoints");
    }
    let dimensions = [site.max.x - site.min.x, site.max.y - site.min.y];
    let report = json!({
        "seed": world.seed(), "generator": world.generation_version(), "kit": kit,
        "site": site.id, "dimensionsMetres": dimensions, "publicJunction": site.junction,
        "publicRoadAccess": site.access, "publicRoadApproach": site.road_approach(),
        "roadSource": format!("{:?}", site.source), "settlement": site.settlement, "distanceBand": format!("{:?}", site.band),
        "parking": site.parking, "sharedYard": site.apron, "forward": site.forward,
        "buildings": demo.visit.buildings.iter().map(|entry| json!({
            "id": entry.building.id,
            "kind": format!("{:?}", entry.building.kind),
            "personnelEntrance": entry.building.id,
            "loadingDoor": entry.building.loading_door,
            "stockroomDoor": entry.building.stockroom_door,
            "hasMezzanine": entry.building.has_mezzanine(),
        })).collect::<Vec<_>>(),
        "stockroomBlockedWhileClosed": demo.stock_blocked,
        "openedDoorsIndependently": demo.opened,
        "visitedRooms": demo.observed, "stairTransitions": demo.stair_trips,
        "restoredFromCheckpoint": demo.restored, "checkpointByteIdentical": true,
        "walks": demo.walks, "captures": demo.frames,
        "returnedToPublicRoad": position(world),
    });
    fs::write(
        expedition.capture_dir.join("estate-report.json"),
        report.to_string(),
    )
    .map_err(|_| "could not write the estate report")?;
    demo.waiting = true;
    demo.delay = 10.0;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::ESTATE_REGION_GENERATOR_VERSION;

    #[test]
    fn selects_reachable_native_estate_witnesses() {
        for seed in [42, 731] {
            let world = RegionalWorld::with_version(seed, ESTATE_REGION_GENERATOR_VERSION)
                .expect("estate world");
            let visit = Visit::choose(&world).unwrap_or_else(|| panic!("no estate on seed {seed}"));
            assert_eq!(visit.buildings[0].room.room, RoomKind::Storage);
            assert!(visit.buildings[0].building.has_mezzanine());
            let [warehouse, workshop, office] =
                visit.buildings.each_ref().map(|entry| entry.building.id);
            assert_eq!(BTreeSet::from([warehouse, workshop, office]).len(), 3);
            assert_eq!(visit.mezzanine.room.at.level, 1);
            assert_eq!(
                visit.site.road_approach().first(),
                Some(&visit.site.junction)
            );
            eprintln!(
                "Seed {seed} estate {:?} from {:?}",
                visit.site.id, visit.site.junction
            );
        }
    }
}
