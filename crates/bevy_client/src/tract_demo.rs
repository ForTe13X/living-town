//! Native public-road, service, commons, and home walk through one fitted tract.

use bevy::prelude::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    time::SystemTime,
};
use worldgen::{
    Feature, Point, PropRole, PropSlot, RoomKind, Terrain,
    regional::{
        FRINGE_ENVELOPE_REGION_GENERATOR_VERSION, RegionalWorld, SettlementTract,
        TRACT_REGION_GENERATOR_VERSION, TractParcel, TractParcelKind, TractTile,
        URBAN_LINK_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

use super::{
    ActionResult, ActiveKit, Expedition, Sandbox, begin_stair, capture_frame, explorer_elevation,
    finished_demo_capture, ground, interact, manhattan, resident_zoom, restore, route_between,
    save_expedition,
};

#[path = "urban_block.rs"]
mod urban_block;

const IMAGES: [&str; 8] = [
    "01-tract-public-road-connection.png",
    "02-tract-street-and-frontages.png",
    "03-tract-service-meeting-room.png",
    "04-tract-common-green.png",
    "05-tract-home-ground-floor.png",
    "06-tract-restored-home.png",
    "07-tract-return-to-public-road.png",
    "04b-tract-neighbor-ground-floor.png",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VisitKind {
    Street,
    NeighborPair,
    UrbanLoop,
}

#[derive(Clone, Copy, Debug)]
struct Gate {
    before: StoreyPosition,
    door: StoreyPosition,
}

struct Room {
    at: StoreyPosition,
    kind: RoomKind,
    fixture: PropSlot,
    gates: Vec<Gate>,
}

struct Building {
    parcel: TractParcel,
    grade: FloorPlan,
    room: Room,
}

struct Upstairs {
    floor: FloorPlan,
    stairs: StairFlight,
    room: Room,
}

struct Visit {
    tract: Point,
    blocks: usize,
    settlement: u32,
    old: Vec<Point>,
    street: Vec<Point>,
    home: Building,
    neighbor: Option<Building>,
    paired_block: Option<usize>,
    service: Building,
    commons: TractParcel,
    green: Point,
    upper: Option<Upstairs>,
    urban: Option<urban_block::Circumference>,
}

#[derive(Clone, Copy, Debug)]
enum Zone {
    Footpath,
    Service,
    Home,
    Neighbor,
    Commons,
    Threshold,
}

#[derive(Debug)]
enum Stage {
    Street(Vec<Point>),
    Cycle(Vec<Point>),
    Walk(StoreyPosition, Zone),
    Open(Gate),
    Observe(Zone),
    Stair(bool),
    Save,
    Frame(usize),
    Still(usize),
}

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn position(world: &Sandbox) -> StoreyPosition {
    StoreyPosition {
        point: world.player(),
        level: world.player_level(),
    }
}

fn public_surface(tile: Option<TractTile>) -> bool {
    matches!(
        tile,
        Some(TractTile::Street | TractTile::Sidewalk | TractTile::Path)
    )
}

fn road(terrain: Terrain) -> bool {
    matches!(terrain, Terrain::Road | Terrain::Bridge)
}

fn inside(parcel: &TractParcel, point: Point) -> bool {
    (parcel.min.x..parcel.max.x).contains(&point.x)
        && (parcel.min.y..parcel.max.y).contains(&point.y)
}

fn target(floor: &FloorPlan, start: Point, wanted: &[(RoomKind, PropRole)]) -> Option<Room> {
    let on_level = |point| StoreyPosition {
        point,
        level: floor.level,
    };
    let walkable = |point| {
        floor.cell(point).is_some_and(FloorCellKind::walkable)
            && floor.props.iter().all(|fixture| fixture.point != point)
    };
    for &(kind, role) in wanted {
        for &fixture in floor.props.iter().filter(|fixture| {
            fixture.role == role && floor.cell(fixture.point) == Some(FloorCellKind::Room(kind))
        }) {
            let point = fixture.point;
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let point = Point::new(point.x + dx, point.y + dy);
                if floor.cell(point) != Some(FloorCellKind::Room(kind)) || !walkable(point) {
                    continue;
                }
                let Some(path) = route_between(start, point, false, walkable) else {
                    continue;
                };
                let gates = std::iter::once(start)
                    .chain(path.iter().copied())
                    .zip(path.iter().copied())
                    .filter_map(|(before, door)| {
                        (floor.cell(door) == Some(FloorCellKind::Door)).then_some(Gate {
                            before: on_level(before),
                            door: on_level(door),
                        })
                    })
                    .collect();
                return Some(Room {
                    at: on_level(point),
                    kind,
                    fixture,
                    gates,
                });
            }
        }
    }
    None
}

fn structure(parcel: &TractParcel) -> Option<worldgen::storeys::BuildingStoreys> {
    parcel.plan()?.resolved_storeys.map(|plan| *plan)
}

impl Visit {
    fn select(world: &RegionalWorld, tract: &SettlementTract, kind: VisitKind) -> Option<Self> {
        let street = tract.street_centerline();
        let tail = tract.road_approach().len().saturating_sub(13);
        let old = tract.road_approach()[tail..].to_vec();
        if old.len() < 2
            || old.last() != Some(&tract.access)
            || street.is_empty()
            || !old.iter().all(|&point| road(world.tile(point).terrain))
            || !street.iter().all(|&point| {
                tract.tile(point) == Some(TractTile::Street) && road(world.tile(point).terrain)
            })
            || !old
                .iter()
                .chain(&street)
                .zip(old.iter().chain(&street).skip(1))
                .all(|(&a, &b)| manhattan(a, b) == 1)
        {
            return None;
        }

        let linked = |parcel: &TractParcel| {
            let edge = street
                .iter()
                .min_by_key(|&&point| manhattan(point, parcel.approach))
                .copied()?;
            route_between(edge, parcel.approach, false, |point| {
                public_surface(tract.tile(point)) && world.tile(point).walkable()
            })
        };
        let service_parcel = tract
            .parcels
            .iter()
            .find(|parcel| parcel.kind == TractParcelKind::Service)?;
        linked(service_parcel)?;
        let plan = structure(service_parcel)?;
        let service_grade = plan.floor(0)?.clone();
        let service_room = target(
            &service_grade,
            service_parcel.id,
            &[
                (RoomKind::Meeting, PropRole::Table),
                (RoomKind::Staff, PropRole::Counter),
            ],
        )?;
        let service = Building {
            parcel: service_parcel.clone(),
            grade: service_grade,
            room: service_room,
        };
        let commons = tract
            .parcels
            .iter()
            .find(|parcel| parcel.kind == TractParcelKind::Commons)?
            .clone();
        linked(&commons)?;
        let [dx, dy] = tract.forward;
        let green = [8, -8, 6, -6].into_iter().find_map(|steps| {
            let point = Point::new(
                commons.approach.x + dx * steps,
                commons.approach.y + dy * steps,
            );
            (inside(&commons, point) && tract.tile(point) == Some(TractTile::Lawn)).then_some(point)
        })?;

        let mut homes: Vec<_> = tract
            .parcels
            .iter()
            .filter_map(|parcel| {
                if parcel.kind != TractParcelKind::Home {
                    return None;
                }
                linked(parcel)?;
                let plan = structure(parcel)?;
                let floor = plan.floor(0)?.clone();
                let room = target(
                    &floor,
                    parcel.id,
                    &[
                        (RoomKind::Living, PropRole::Table),
                        (RoomKind::Rest, PropRole::Cot),
                    ],
                )?;
                let upper = plan.stairs.iter().find_map(|&stairs| {
                    route_between(room.at.point, stairs.lower.point, false, |point| {
                        (matches!(floor.cell(point), Some(FloorCellKind::Room(_)))
                            || room.gates.iter().any(|gate| gate.door.point == point))
                            && floor.props.iter().all(|prop| prop.point != point)
                    })?;
                    let above = plan.floor(stairs.upper.level)?.clone();
                    let room = target(
                        &above,
                        stairs.upper.point,
                        &[(RoomKind::Rest, PropRole::Cot)],
                    )?;
                    route_between(room.at.point, stairs.upper.point, false, |point| {
                        above.cell(point).is_some_and(FloorCellKind::walkable)
                            && above.props.iter().all(|prop| prop.point != point)
                    })?;
                    Some(Upstairs {
                        floor: above,
                        stairs,
                        room,
                    })
                });
                Some((
                    Building {
                        parcel: parcel.clone(),
                        grade: floor,
                        room,
                    },
                    upper,
                ))
            })
            .collect();
        homes.sort_unstable_by_key(|(home, upper)| {
            (
                upper.is_none(),
                manhattan(home.parcel.id, tract.access),
                home.parcel.id,
            )
        });
        let (home, upper, neighbor, paired_block) = if kind == VisitKind::NeighborPair {
            let preferred_block = world.seed() == 42 && tract.settlement == 993;
            let (block, a, b) = tract
                .blocks
                .iter()
                .filter(|block| !preferred_block || block.index == 2)
                .find_map(|block| {
                    let in_block = |point: Point| {
                        (block.min.x..block.max.x).contains(&point.x)
                            && (block.min.y..block.max.y).contains(&point.y)
                    };
                    homes.iter().enumerate().find_map(|(a, (home, _))| {
                        if !in_block(home.parcel.id) {
                            return None;
                        }
                        homes
                            .iter()
                            .enumerate()
                            .skip(a + 1)
                            .find_map(|(b, (next, _))| {
                                (in_block(next.parcel.id)
                                    && home.grade.canonical_cells(false)
                                        == next.grade.canonical_cells(false)
                                    && home.grade.canonical_cells(true)
                                        != next.grade.canonical_cells(true))
                                .then_some((block.index, a, b))
                            })
                    })
                })?;
            let (neighbor, _) = homes.remove(b);
            let (home, upper) = homes.remove(a);
            (home, upper, Some(neighbor), Some(block))
        } else {
            let (home, upper) = homes.into_iter().next()?;
            (home, upper, None, None)
        };
        Some(Self {
            tract: tract.id,
            blocks: tract.blocks.len(),
            settlement: tract.settlement,
            old,
            street,
            home,
            neighbor,
            paired_block,
            service,
            commons,
            green,
            upper,
            urban: None,
        })
    }

    fn station(&self, approach: Point) -> usize {
        self.street
            .iter()
            .copied()
            .enumerate()
            .min_by_key(|&(_, point)| manhattan(point, approach))
            .map_or(0, |(index, _)| index)
    }

    fn stages(&self) -> VecDeque<Stage> {
        use Stage::{Frame, Still, Street, Walk};
        if let Some(urban) = &self.urban {
            return urban.stages(self);
        }
        let mut steps = VecDeque::from([Street(self.old.clone()), Frame(0), Still(0)]);
        let service = self.station(self.service.parcel.approach);
        let commons = self.station(self.commons.approach);
        let home = self.station(self.home.parcel.approach);
        let toward = |from: usize, to: usize| {
            if from <= to {
                self.street[from..=to].to_vec()
            } else {
                self.street[to..=from].iter().rev().copied().collect()
            }
        };
        // Pause by an occupied street frontage before continuing to civic rooms.
        let first = service.min(home);
        steps.extend([Street(self.street[..=first].to_vec()), Frame(1), Still(1)]);
        steps.push_back(Street(toward(first, service)));
        append_visit(&mut steps, &self.service, Zone::Service);
        steps.extend([Frame(2), Still(2)]);
        append_exit(&mut steps, &self.service, Zone::Service);
        steps.extend([
            Walk(grade(self.street[service]), Zone::Footpath),
            Street(toward(service, commons)),
            Walk(grade(self.commons.approach), Zone::Footpath),
            Walk(grade(self.green), Zone::Commons),
            Frame(3),
            Still(3),
            Walk(grade(self.commons.approach), Zone::Commons),
            Walk(grade(self.street[commons]), Zone::Footpath),
        ]);
        let mut from = commons;
        if let Some(neighbor) = &self.neighbor {
            let station = self.station(neighbor.parcel.approach);
            steps.push_back(Street(toward(commons, station)));
            append_visit(&mut steps, neighbor, Zone::Neighbor);
            steps.extend([Frame(7), Still(7)]);
            append_exit(&mut steps, neighbor, Zone::Neighbor);
            steps.push_back(Walk(grade(self.street[station]), Zone::Footpath));
            from = station;
        }
        steps.push_back(Street(toward(from, home)));
        append_visit(&mut steps, &self.home, Zone::Home);
        steps.extend([Frame(4), Still(4)]);
        self.append_checkpoint(&mut steps);
        append_exit(&mut steps, &self.home, Zone::Home);
        steps.extend([
            Walk(grade(self.street[home]), Zone::Footpath),
            Street(toward(home, 0)),
            Street(self.old.iter().rev().copied().collect()),
            Frame(6),
            Still(6),
        ]);
        steps
    }

    fn append_checkpoint(&self, steps: &mut VecDeque<Stage>) {
        use Stage::{Frame, Observe, Open, Save, Still, Walk};
        if let Some(upper) = &self.upper {
            steps.extend([Walk(upper.stairs.lower, Zone::Home), Stage::Stair(true)]);
            for &gate in &upper.room.gates {
                steps.extend([Walk(gate.before, Zone::Home), Open(gate)]);
            }
            steps.extend([
                Walk(upper.room.at, Zone::Home),
                Observe(Zone::Home),
                Save,
                Frame(5),
                Still(5),
                Walk(upper.stairs.upper, Zone::Home),
                Stage::Stair(false),
            ]);
        } else {
            steps.extend([Save, Frame(5), Still(5)]);
        }
    }

    fn images(&self) -> &'static [&'static str] {
        if self.urban.is_some() {
            &urban_block::IMAGES
        } else if self.neighbor.is_some() {
            &IMAGES
        } else {
            &IMAGES[..7]
        }
    }

    fn surface(&self, world: &Sandbox, point: Point) -> Option<TractTile> {
        if self.urban.is_some() {
            world.urban_district_tile_at(point)
        } else {
            world.settlement_tract_tile_at(point)
        }
    }
}

fn append_visit(steps: &mut VecDeque<Stage>, target: &Building, zone: Zone) {
    let before = grade(target.parcel.approach);
    let door = grade(target.parcel.id);
    steps.extend([
        Stage::Walk(before, Zone::Footpath),
        Stage::Open(Gate { before, door }),
        Stage::Walk(door, Zone::Threshold),
    ]);
    for &gate in &target.room.gates {
        steps.extend([Stage::Walk(gate.before, zone), Stage::Open(gate)]);
    }
    steps.extend([Stage::Walk(target.room.at, zone), Stage::Observe(zone)]);
}

fn append_exit(steps: &mut VecDeque<Stage>, target: &Building, zone: Zone) {
    steps.extend([
        Stage::Walk(grade(target.parcel.id), zone),
        Stage::Walk(grade(target.parcel.approach), Zone::Threshold),
    ]);
}

#[derive(Resource)]
pub(super) struct TractDemo {
    visit: Visit,
    stages: VecDeque<Stage>,
    start: SystemTime,
    arrival: Option<StoreyPosition>,
    delay: f32,
    waiting: bool,
    saved: Option<StoreyPosition>,
    doors: Vec<StoreyPosition>,
    candidates: Vec<StoreyPosition>,
    rooms: Vec<Value>,
    captures: Vec<Value>,
    stair_trips: Vec<[StoreyPosition; 2]>,
    street_steps: Vec<Point>,
    cycle_steps: Vec<Point>,
    walked: usize,
    seams: usize,
    green: bool,
}

impl TractDemo {
    pub(super) fn build(
        seed: u64,
        kind: VisitKind,
        tract_at: Option<Point>,
    ) -> Option<(Sandbox, Self)> {
        let version = if tract_at.is_some() {
            FRINGE_ENVELOPE_REGION_GENERATOR_VERSION
        } else if kind == VisitKind::UrbanLoop {
            URBAN_LINK_REGION_GENERATOR_VERSION
        } else {
            TRACT_REGION_GENERATOR_VERSION
        };
        let region = RegionalWorld::with_version(seed, version)?;
        let visit = {
            let world = &region;
            let mut fitted: Vec<_> = if kind == VisitKind::UrbanLoop {
                world
                    .urban_districts()
                    .iter()
                    .filter_map(|site| urban_block::select(world, site))
                    .collect()
            } else {
                world
                    .settlement_tracts()
                    .iter()
                    .filter(|site| tract_at.is_none_or(|id| site.id == id))
                    .filter_map(|site| Visit::select(world, site, kind))
                    .collect()
            };
            fitted.sort_unstable_by_key(|visit| {
                let preferred_settlement = match (seed, kind) {
                    (731, VisitKind::Street) => Some(410),
                    (42, VisitKind::NeighborPair) => Some(993),
                    (42, VisitKind::UrbanLoop) => Some(156),
                    _ => None,
                };
                (
                    preferred_settlement.is_some_and(|id| visit.settlement != id),
                    visit.upper.is_none(),
                    visit.blocks < 4,
                    manhattan(world.spawn(), visit.tract),
                    visit.tract,
                )
            });
            fitted.into_iter().next()?
        };
        let world = Sandbox::from_region_at(region, visit.old[0])?;
        let stages = visit.stages();
        let candidates = [&visit.home.grade, &visit.service.grade]
            .into_iter()
            .chain(visit.neighbor.iter().map(|home| &home.grade))
            .chain(visit.upper.iter().map(|upper| &upper.floor))
            .flat_map(|floor| {
                floor.cells.iter().filter_map(|cell| {
                    (cell.kind == FloorCellKind::Door).then_some(StoreyPosition {
                        point: cell.point,
                        level: floor.level,
                    })
                })
            })
            .collect();
        Some((
            world,
            Self {
                visit,
                stages,
                start: SystemTime::now(),
                arrival: None,
                delay: 0.65,
                waiting: false,
                saved: None,
                doors: Vec::new(),
                candidates,
                rooms: Vec::new(),
                captures: Vec::new(),
                stair_trips: Vec::new(),
                street_steps: Vec::new(),
                cycle_steps: Vec::new(),
                walked: 0,
                seams: 0,
                green: false,
            },
        ))
    }
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<TractDemo>>,
    kit: Res<ActiveKit>,
    mut expedition: ResMut<Expedition>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else { return };
    if !expedition.path.is_empty() || expedition.stair_motion.is_some() {
        return;
    }
    demo.delay -= time.delta_secs();
    if demo.waiting {
        if demo
            .visit
            .images()
            .iter()
            .all(|image| finished_demo_capture(&expedition.capture_dir.join(image), demo.start))
        {
            exit.write(AppExit::Success);
        } else if demo.delay <= 0.0 {
            eprintln!("The tract captures did not finish");
            exit.write(AppExit::error());
        }
        return;
    }
    if demo.delay > 0.0 {
        return;
    }
    let current = position(&expedition.world);
    if let Some(target) = demo.arrival.take()
        && target != current
    {
        eprintln!("The tract walk did not reach {target:?}");
        exit.write(AppExit::error());
        return;
    }
    if current == grade(demo.visit.green) {
        demo.green = true;
    }
    let stage = demo.stages.pop_front();
    let result = match stage.as_ref() {
        Some(stage) => step(&mut commands, &mut expedition, &mut demo, stage),
        None => finish(&expedition, &mut demo, kit.0.name()),
    };
    if let Err(error) = result {
        eprintln!("The tract visit failed at {stage:?}: {error}");
        exit.write(AppExit::error());
    }
}

fn install_path(
    demo: &mut TractDemo,
    expedition: &mut Expedition,
    current: StoreyPosition,
    to: StoreyPosition,
    path: VecDeque<Point>,
) {
    demo.walked += path.len();
    demo.seams += std::iter::once(current.point)
        .chain(path.iter().copied())
        .zip(path.iter().copied())
        .filter(|(a, b)| a.chunk() != b.chunk())
        .count();
    expedition.path = path;
    expedition.camera_focus = None;
    demo.arrival = Some(to);
}

fn step(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut TractDemo,
    stage: &Stage,
) -> Result<(), &'static str> {
    let current = position(&expedition.world);
    demo.delay = match *stage {
        Stage::Street(ref cells) | Stage::Cycle(ref cells) => {
            let cells = if cells.first() == Some(&current.point) {
                &cells[1..]
            } else {
                cells.as_slice()
            };
            let world = &expedition.world;
            if current.level != 0
                || !cells
                    .iter()
                    .all(|&p| road(world.tile(p).terrain) && world.is_walkable(p))
                || !std::iter::once(current.point)
                    .chain(cells.iter().copied())
                    .zip(cells.iter().copied())
                    .all(|(a, b)| manhattan(a, b) == 1)
            {
                return Err("the exact public road or new street was blocked");
            }
            if matches!(stage, Stage::Cycle(_)) {
                if demo
                    .cycle_steps
                    .last()
                    .is_some_and(|&point| point != current.point)
                    || !cells.iter().all(|&point| {
                        world.urban_district_tile_at(point) == Some(TractTile::Street)
                    })
                {
                    return Err("the visit left its scheduled street circuit");
                }
                if demo.cycle_steps.is_empty() {
                    demo.cycle_steps.push(current.point);
                }
                demo.cycle_steps.extend(cells);
            }
            demo.street_steps.extend(cells);
            let target = grade(cells.last().copied().unwrap_or(current.point));
            install_path(
                demo,
                expedition,
                current,
                target,
                cells.iter().copied().collect(),
            );
            0.10
        }
        Stage::Walk(target, zone) => {
            if current.level != target.level {
                return Err("a foot leg tried to change floor");
            }
            let world = &expedition.world;
            let path = match zone {
                Zone::Footpath => route_between(current.point, target.point, false, |p| {
                    public_surface(demo.visit.surface(world, p)) && world.is_walkable(p)
                }),
                Zone::Commons => route_between(current.point, target.point, false, |p| {
                    inside(&demo.visit.commons, p)
                        && matches!(
                            demo.visit.surface(world, p),
                            Some(TractTile::Path | TractTile::Lawn)
                        )
                        && world.is_walkable(p)
                }),
                Zone::Service | Zone::Home | Zone::Neighbor => {
                    let floor = if matches!(zone, Zone::Service) {
                        &demo.visit.service.grade
                    } else if matches!(zone, Zone::Neighbor) {
                        &demo
                            .visit
                            .neighbor
                            .as_ref()
                            .ok_or("missing neighboring home")?
                            .grade
                    } else if current.level == 0 {
                        &demo.visit.home.grade
                    } else {
                        &demo
                            .visit
                            .upper
                            .as_ref()
                            .ok_or("missing home upper floor")?
                            .floor
                    };
                    route_between(current.point, target.point, false, |p| {
                        floor.cell(p).is_some() && world.is_walkable(p)
                    })
                }
                Zone::Threshold => (manhattan(current.point, target.point) == 1
                    && world.is_walkable(target.point))
                .then(|| VecDeque::from([target.point])),
            }
            .ok_or("the sidewalk, green, or room path was blocked")?;
            install_path(demo, expedition, current, target, path);
            0.10
        }
        Stage::Open(gate) => {
            let world = &expedition.world;
            if current != gate.before
                || current.level != gate.door.level
                || manhattan(current.point, gate.door.point) != 1
                || world.door_open_at(gate.door)
                || world.is_walkable(gate.door.point)
                || world.interaction_feature(gate.door.point) != Some(Feature::Door)
            {
                return Err("a planned entrance was not closed at the actual approach");
            }
            let other: Vec<_> = demo
                .candidates
                .iter()
                .filter(|&&door| door != gate.door)
                .map(|&door| (door, world.door_open_at(door)))
                .collect();
            if interact(expedition, gate.door.point) != ActionResult::DoorOpened
                || !expedition.world.door_open_at(gate.door)
                || other
                    .iter()
                    .any(|&(door, open)| expedition.world.door_open_at(door) != open)
            {
                return Err("opening a door changed another building or room gate");
            }
            demo.doors.push(gate.door);
            0.17
        }
        Stage::Observe(zone) => {
            let (id, room) = if matches!(zone, Zone::Service) {
                (demo.visit.service.parcel.id, &demo.visit.service.room)
            } else if matches!(zone, Zone::Neighbor) {
                let neighbor = demo
                    .visit
                    .neighbor
                    .as_ref()
                    .ok_or("missing neighboring home")?;
                (neighbor.parcel.id, &neighbor.room)
            } else if current.level == 0 {
                (demo.visit.home.parcel.id, &demo.visit.home.room)
            } else {
                (
                    demo.visit.home.parcel.id,
                    &demo
                        .visit
                        .upper
                        .as_ref()
                        .ok_or("missing home mezzanine")?
                        .room,
                )
            };
            if current != room.at
                || expedition.world.active_interior().is_none_or(|plan| {
                    plan.id != id
                        || plan
                            .floor(current.level)
                            .and_then(|floor| floor.cell(current.point))
                            != Some(FloorCellKind::Room(room.kind))
                })
                || expedition.world.is_walkable(room.fixture.point)
            {
                return Err("the visit missed an owned, furnished room");
            }
            demo.rooms
                .push(json!({"building":id, "room":format!("{:?}",room.kind),
                "position":current, "solidFixture":room.fixture.point}));
            0.10
        }
        Stage::Stair(up) => {
            let stairs = demo
                .visit
                .upper
                .as_ref()
                .ok_or("missing fitted home stairs")?
                .stairs;
            let (from, to) = if up {
                (stairs.lower, stairs.upper)
            } else {
                (stairs.upper, stairs.lower)
            };
            if current != from || !begin_stair(expedition, up) || position(&expedition.world) != to
            {
                return Err("the fitted home's stair transition failed");
            }
            expedition.camera_focus = None;
            demo.stair_trips.push([from, to]);
            0.14
        }
        Stage::Save => {
            let bytes = expedition
                .world
                .to_json()
                .map_err(|_| "could not serialize tract checkpoint")?;
            if !save_expedition(expedition)
                || !restore(commands, expedition)
                || position(&expedition.world) != current
                || !expedition.world.to_json().is_ok_and(|after| after == bytes)
                || demo
                    .doors
                    .iter()
                    .any(|&door| !expedition.world.door_open_at(door))
            {
                return Err("the tract checkpoint changed position or door state after reload");
            }
            demo.saved = Some(current);
            0.40
        }
        Stage::Frame(index) => {
            frame(expedition, &demo.visit, index);
            0.85
        }
        Stage::Still(index) => {
            let image = demo.visit.images()[index];
            capture_frame(commands, expedition, image);
            demo.captures
                .push(json!({"image":image,"position":current}));
            0.28
        }
    };
    Ok(())
}

fn frame(expedition: &mut Expedition, visit: &Visit, index: usize) {
    let player = ground(expedition.world.player());
    let center = |parcel: &TractParcel| ground(parcel.min).midpoint(ground(parcel.max));
    let access = ground(*visit.old.last().expect("verified public road"));
    let approach = visit
        .urban
        .as_ref()
        .map_or(visit.street.as_slice(), |urban| urban.ingress.as_slice());
    let connection = access.lerp(ground(approach[8.min(approach.len() - 1)]), 0.55);
    let (focus, zoom, label) = match index {
        0 => (
            connection,
            2.3,
            "The new small street joins the existing public road.",
        ),
        1 => (
            player.lerp(ground(visit.home.parcel.id), 0.28),
            3.65,
            "Sidewalks serve homes and the service building on the new street.",
        ),
        2 => (
            player.lerp(ground(visit.service.parcel.id), 0.46),
            1.24,
            "A separate entrance leads to the public meeting room.",
        ),
        3 => (
            player.lerp(center(&visit.commons), 0.49),
            2.7,
            "The paved path opens into a shared green.",
        ),
        4 => (
            player.lerp(ground(visit.home.parcel.id), 0.42),
            1.12,
            "The home has furnished rooms behind its own front door.",
        ),
        5 => (
            player.lerp(ground(visit.home.parcel.id), 0.26),
            1.12,
            "The checkpoint restored the home position and the doors opened along the route.",
        ),
        7 if visit.urban.is_some() => (
            player.lerp(ground(visit.street[10.min(visit.street.len() - 1)]), 0.30),
            2.8,
            "The street loop closes at the junction where the circuit began.",
        ),
        7 => (
            player.lerp(
                ground(visit.neighbor.as_ref().expect("paired tour").parcel.id),
                0.35,
            ),
            1.12,
            "The neighboring home uses a different arrangement of rooms.",
        ),
        _ => (
            player.lerp(connection, 0.31),
            2.6,
            "Back on the original road by the same street connection.",
        ),
    };
    let focus = focus + Vec3::Y * explorer_elevation(&expedition.world);
    expedition.zoom = resident_zoom(expedition.world.player(), focus, zoom).max(0.50);
    expedition.camera_focus = Some(focus);
    expedition.status = match (visit.urban.is_some(), index) {
        (true, 1) => "Connected streets and sidewalks serve both occupied blocks.",
        (true, 2) => "The workplace has its own street entrance and furnished rooms.",
        (true, 6) => "Back on the original public road after the full street circuit.",
        _ => label,
    }
    .into();
}

fn finish(expedition: &Expedition, demo: &mut TractDemo, kit: &str) -> Result<(), &'static str> {
    let world = &expedition.world;
    let visit = &demo.visit;
    let old_start = visit.old[0];
    let upstairs = visit.upper.is_some();
    let street = demo
        .street_steps
        .iter()
        .filter(|&&point| visit.street.contains(&point))
        .count();
    let footprint: BTreeSet<_> = visit.street.iter().copied().collect();
    let unique: BTreeSet<_> = demo
        .street_steps
        .iter()
        .copied()
        .filter(|point| footprint.contains(point))
        .collect();
    if position(world) != grade(old_start)
        || world.active_interior().is_some()
        || demo.saved.is_none()
        || !road(world.tile(old_start).terrain)
        || !demo.green
        || unique.len() < 2
        || demo.rooms.len() != 2 + usize::from(upstairs) + usize::from(visit.neighbor.is_some())
        || demo.stair_trips.len() != 2 * usize::from(upstairs)
        || demo.captures.len() != visit.images().len()
        || demo
            .candidates
            .iter()
            .any(|&door| world.door_open_at(door) != demo.doors.contains(&door))
    {
        return Err(
            "the tract round trip did not match its measured street, doors, rooms, and checkpoints",
        );
    }
    if visit
        .urban
        .as_ref()
        .is_some_and(|loop_plan| demo.cycle_steps != loop_plan.walk)
    {
        return Err("the visits did not close exactly one complete street circuit");
    }
    let mut report = json!({
        "seed":world.seed(), "version":world.generation_version(), "kit":kit,
        "tract":visit.tract, "settlement":visit.settlement, "blocks":visit.blocks,
        "originalRoad":visit.old, "roadJunctionAccess":visit.old.last(),
        "newStreetLengthMetres":visit.street.len(), "newStreetTilesTraversed":unique.len(),
        "totalNewStreetSteps":street, "walkingSteps":demo.walked, "chunkBoundarySteps":demo.seams,
        "home":visit.home.parcel.id, "relocatedDonor":visit.home.parcel.donor,
        "homeFamily":visit.home.parcel.compact_family().map(|family| format!("{family:?}")),
        "pairedBlock":visit.paired_block,
        "neighborHome":visit.neighbor.as_ref().map(|neighbor| json!({
            "entrance": neighbor.parcel.id, "donor": neighbor.parcel.donor,
            "family": neighbor.parcel.compact_family().map(|family| format!("{family:?}")),
        })),
        "service":visit.service.parcel.id, "commons":visit.commons.id, "lawnVisit":visit.green,
        "rooms":demo.rooms, "independentDoorsOpened":demo.doors, "stairTransitions":demo.stair_trips,
        "checkpoint":demo.saved, "saveReloadByteIdentical":true,
        "captures":demo.captures, "returnedToOriginalPublicRoad":position(world),
    });
    if let Some(loop_plan) = &visit.urban {
        report["urbanLoop"] = json!({
            "publicRoadAccesses": loop_plan.entrances,
            "enteredThrough": loop_plan.entrances[0],
            "existingRoadConnection": loop_plan.ingress,
            "circuitStart": demo.cycle_steps.first(),
            "circuitEnd": demo.cycle_steps.last(),
            "loopSteps": demo.cycle_steps.len() - 1,
            "closedCircuitVerified": true,
            "homeFront": visit.home.parcel.forward,
            "workplaceFront": visit.service.parcel.forward,
            "distinctFrontagesVerified": visit.home.parcel.forward != visit.service.parcel.forward,
            "walkedCenterline": demo.cycle_steps,
        });
    }
    let report_name = if visit.urban.is_some() {
        "urban-block-report.json"
    } else {
        "tract-report.json"
    };
    fs::write(expedition.capture_dir.join(report_name), report.to_string())
        .map_err(|_| "could not write the tract report")?;
    demo.waiting = true;
    demo.delay = 10.0;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_fringe_tract_tours_its_additional_home() {
        let address = Point::new(55_802, -192_369);
        let (world, trip) = TractDemo::build(42, VisitKind::Street, Some(address)).unwrap();
        assert_eq!(
            world.generation_version(),
            FRINGE_ENVELOPE_REGION_GENERATOR_VERSION
        );
        assert_eq!(trip.visit.tract, address);
        assert!(trip.visit.home.parcel.donor.is_none());
    }

    #[test]
    fn scripted_witnesses_match_the_measured_village_and_neighboring_pair() {
        let (_, village) =
            TractDemo::build(731, VisitKind::Street, None).expect("village tract visit");
        assert_eq!(village.visit.settlement, 410);
        let (_, pair) =
            TractDemo::build(42, VisitKind::NeighborPair, None).expect("neighboring homes visit");
        let neighbor = pair.visit.neighbor.as_ref().expect("second fitted home");
        assert_eq!(pair.visit.settlement, 993);
        assert_eq!(pair.visit.paired_block, Some(2));
        assert_eq!(
            BTreeSet::from([pair.visit.home.parcel.id, neighbor.parcel.id]),
            BTreeSet::from([Point::new(31211, 293575), Point::new(31234, 293574)])
        );
        assert_eq!(
            pair.visit.home.grade.canonical_cells(false),
            neighbor.grade.canonical_cells(false)
        );
        assert_ne!(
            pair.visit.home.grade.canonical_cells(true),
            neighbor.grade.canonical_cells(true)
        );
    }
}
