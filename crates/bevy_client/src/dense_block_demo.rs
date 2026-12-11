//! Native street walks and private dwelling visits through fitted housing.

#[path = "housing_mix_walk.rs"]
mod housing_mix;

#[path = "attached_homes_walk.rs"]
mod attached;

use bevy::prelude::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    time::SystemTime,
};
use worldgen::{
    BuildingKind, BuildingPlan, Feature, Point, PropRole, RoomKind,
    regional::{HousingMixPair, RegionalWorld, TractTile, URBAN_DENSITY_REGION_GENERATOR_VERSION},
    storeys::{DwellingPlan, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

use super::{
    ActionResult, ActiveKit, Expedition, Sandbox, begin_stair, capture_frame, explorer_elevation,
    finished_demo_capture, ground, interact, manhattan, resident_zoom, restore, route_between,
    route_crossings, save_expedition,
};

const CAPTURES: [&str; 7] = [
    "01-dense-block-and-crossing.png",
    "02-first-stack-frontage.png",
    "03-first-stack-ground-dwelling.png",
    "04-second-stack-frontage.png",
    "05-second-stack-closed-private-door.png",
    "06-second-stack-restored-bedroom.png",
    "07-back-on-public-sidewalk.png",
];

#[derive(Clone, Copy, Debug)]
struct Door {
    at: StoreyPosition,
    from: StoreyPosition,
}

struct Flat {
    entry: Door,
    internal: Vec<Door>,
    room: StoreyPosition,
    kind: RoomKind,
    fixture: Point,
    donor: Option<Point>,
}

struct Stack {
    approach: Point,
    plan: BuildingPlan,
    stairs: Option<StairFlight>,
    flat: Flat,
}

enum Neighborhood {
    Dense {
        site: Point,
        block: usize,
        area: [usize; 2],
    },
    Mixed(HousingMixPair),
    Attached(Box<attached::Group>),
}

struct Visit {
    settlement: u32,
    neighborhood: Neighborhood,
    min: Point,
    max: Point,
    crossing: Vec<Point>,
    stacks: [Stack; 2],
    neighbors: Vec<StoreyPosition>,
}

#[derive(Clone, Copy, Debug)]
enum Area {
    Public,
    Owned(usize),
    Threshold,
}

#[derive(Debug)]
enum Stage {
    Crossing(Vec<Point>),
    Walk(StoreyPosition, Area),
    Gate(Door),
    Private(usize),
    StreetDoor(usize),
    KitchenExtension(usize),
    AboveKitchen,
    Siblings(usize),
    Observe(usize),
    Stair(usize, bool),
    Frontage(usize, bool),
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

fn public(tile: Option<TractTile>) -> bool {
    matches!(
        tile,
        Some(TractTile::Street | TractTile::Sidewalk | TractTile::Path)
    )
}

fn clear(floor: &FloorPlan, point: Point, pass: impl Fn(Point) -> bool) -> bool {
    floor.cell(point).is_some_and(|cell| {
        matches!(cell, FloorCellKind::Room(_)) || cell == FloorCellKind::Door && pass(point)
    }) && floor.props.iter().all(|fixture| fixture.point != point)
}

fn choose_flat(
    floor: &FloorPlan,
    from: Point,
    unit: &DwellingPlan,
    wanted: &[(RoomKind, PropRole)],
    donor: Option<Point>,
) -> Option<Flat> {
    let at = |point| StoreyPosition {
        point,
        level: floor.level,
    };
    let lobby = route_between(from, unit.entrance.point, true, |point| {
        clear(floor, point, |_| false)
    })?;
    let entry = Door {
        at: unit.entrance,
        from: at(lobby.back().copied().unwrap_or(from)),
    };
    // Dwelling cells describe rooms. An internal door connects two rooms of this flat.
    let owns_room = |point| unit.cells.binary_search(&point).is_ok();
    let inside = |point: Point| {
        point == unit.entrance.point
            || owns_room(point)
            || floor.cell(point) == Some(FloorCellKind::Door)
                && [(1, 0), (0, 1)].into_iter().any(|(dx, dy)| {
                    owns_room(Point::new(point.x - dx, point.y - dy))
                        && owns_room(Point::new(point.x + dx, point.y + dy))
                })
    };
    for &(kind, role) in wanted {
        for fixture in floor.props.iter().filter(|prop| {
            prop.role == role
                && inside(prop.point)
                && floor.cell(prop.point) == Some(FloorCellKind::Room(kind))
        }) {
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let point = Point::new(fixture.point.x + dx, fixture.point.y + dy);
                if !inside(point)
                    || floor.cell(point) != Some(FloorCellKind::Room(kind))
                    || !clear(floor, point, |_| false)
                {
                    continue;
                }
                let Some(path) = route_between(unit.entrance.point, point, false, |step| {
                    inside(step) && clear(floor, step, |_| true)
                }) else {
                    continue;
                };
                let internal = std::iter::once(unit.entrance.point)
                    .chain(path.iter().copied())
                    .zip(path.iter().copied())
                    .filter_map(|(from, door)| {
                        (floor.cell(door) == Some(FloorCellKind::Door)).then_some(Door {
                            at: at(door),
                            from: at(from),
                        })
                    })
                    .collect();
                return Some(Flat {
                    entry,
                    internal,
                    room: at(point),
                    kind,
                    fixture: fixture.point,
                    donor,
                });
            }
        }
    }
    None
}

impl Visit {
    fn captures(&self) -> &'static [&'static str] {
        match self.neighborhood {
            Neighborhood::Dense { .. } => &CAPTURES,
            Neighborhood::Mixed(_) => &housing_mix::CAPTURES,
            Neighborhood::Attached(ref group) => group.captures(),
        }
    }

    fn select(world: &RegionalWorld, site: &worldgen::regional::UrbanDistrict) -> Option<Self> {
        let block = site.dense_block()?;
        let coverage = site.block_coverage(block)?;
        let crossing: Vec<_> = site.dense_walk().collect();
        if crossing.len() < 2
            || !crossing
                .windows(2)
                .all(|pair| manhattan(pair[0], pair[1]) == 1)
            || !crossing.iter().all(|&point| {
                matches!(
                    site.tile(point),
                    Some(TractTile::Path | TractTile::Sidewalk)
                )
            })
            || [crossing[0], *crossing.last()?]
                .into_iter()
                .any(|point| site.tile(point) != Some(TractTile::Sidewalk))
        {
            return None;
        }
        let by_foot = |from, to| {
            route_between(from, to, false, |point| {
                public(site.tile(point)) && world.tile(point).walkable()
            })
        };
        let mut stacks: Vec<_> = site
            .parcels
            .iter()
            .filter_map(|parcel| {
                let plan = parcel.plan()?;
                (plan.kind == BuildingKind::Apartment).then_some((parcel, plan))
            })
            .collect();
        if stacks.len() != 2 {
            return None;
        }
        let exit = *crossing.last()?;
        stacks.sort_unstable_by_key(|(parcel, _)| (manhattan(exit, parcel.approach), parcel.id));
        by_foot(exit, stacks[0].0.approach)?;
        by_foot(stacks[0].0.approach, stacks[1].0.approach)?;
        let mut visits = Vec::new();
        let mut neighbors = Vec::new();
        for (index, (parcel, plan)) in stacks.into_iter().enumerate() {
            let floors = plan.resolved_storeys.as_deref()?;
            let stairs = (index == 1)
                .then(|| {
                    floors
                        .stairs
                        .iter()
                        .find(|stairs| stairs.lower.level == 0)
                        .copied()
                })
                .flatten();
            let start = match (index, stairs) {
                (0, _) => grade(parcel.id),
                (_, Some(stairs)) => {
                    let lower = floors.floor(0)?;
                    route_between(parcel.id, stairs.lower.point, false, |point| {
                        clear(lower, point, |_| false)
                    })?;
                    stairs.upper
                }
                _ => return None,
            };
            let floor = floors.floor(start.level)?;
            let wanted = if index == 0 {
                [
                    (RoomKind::Living, PropRole::Chair),
                    (RoomKind::Living, PropRole::Table),
                ]
            } else {
                [
                    (RoomKind::Rest, PropRole::Cot),
                    (RoomKind::Bath, PropRole::Counter),
                ]
            };
            let flat = plan
                .dwellings
                .iter()
                .filter(|unit| unit.entrance.level == start.level)
                .find_map(|unit| {
                    let donor = site
                        .dwelling_relocations()
                        .find(|relocation| {
                            relocation.building == parcel.id && relocation.entrance == unit.entrance
                        })?
                        .donor;
                    choose_flat(floor, start.point, unit, &wanted, Some(donor))
                })?;
            neighbors.extend(
                plan.dwellings
                    .iter()
                    .map(|unit| unit.entrance)
                    .filter(|&entrance| entrance != flat.entry.at),
            );
            visits.push(Stack {
                approach: parcel.approach,
                plan,
                stairs,
                flat,
            });
        }
        Some(Self {
            neighborhood: Neighborhood::Dense {
                site: site.id,
                block,
                area: [coverage.footprint_m2, coverage.face_m2],
            },
            settlement: site.settlement,
            min: coverage.min,
            max: coverage.max,
            crossing,
            stacks: visits.try_into().ok()?,
            neighbors,
        })
    }

    fn script(&self) -> VecDeque<Stage> {
        use Stage::{Crossing, Frame, Gate, Observe, Private, Save, Stair, Still, Walk};
        if let Neighborhood::Mixed(pair) = &self.neighborhood {
            return housing_mix::script(self, pair);
        }
        if let Neighborhood::Attached(group) = &self.neighborhood {
            return attached::script(self, group);
        }
        let midpoint = self.crossing.len() / 2;
        let mut stages = VecDeque::from([
            Crossing(self.crossing[..=midpoint].to_vec()),
            Frame(0),
            Still(0),
            Crossing(self.crossing[midpoint..].to_vec()),
        ]);
        for (index, stack) in self.stacks.iter().enumerate() {
            let owned = Area::Owned(index);
            let door = Door {
                at: grade(stack.plan.id),
                from: grade(stack.approach),
            };
            let exterior = if index == 0 { 1 } else { 3 };
            stages.extend([
                Walk(door.from, Area::Public),
                Frame(exterior),
                Still(exterior),
                Gate(door),
                Walk(door.at, Area::Threshold),
            ]);
            if let Some(stairs) = stack.stairs {
                stages.extend([Walk(stairs.lower, owned), Stair(index, true)]);
            }
            stages.extend([Walk(stack.flat.entry.from, owned), Private(index)]);
            if index == 1 {
                stages.extend([Frame(4), Still(4)]);
            }
            stages.push_back(Gate(stack.flat.entry));
            for &door in &stack.flat.internal {
                stages.extend([Walk(door.from, owned), Gate(door)]);
            }
            stages.extend([Walk(stack.flat.room, owned), Observe(index)]);
            if let Some(stairs) = stack.stairs {
                stages.extend([
                    Save,
                    Frame(5),
                    Still(5),
                    Walk(stairs.upper, owned),
                    Stair(index, false),
                ]);
            } else {
                stages.extend([Frame(2), Still(2)]);
            }
            stages.extend([
                Walk(grade(stack.plan.id), owned),
                Walk(grade(stack.approach), Area::Threshold),
            ]);
        }
        stages.extend([
            Walk(
                grade(*self.crossing.last().expect("defined crossing")),
                Area::Public,
            ),
            Frame(6),
            Still(6),
        ]);
        stages
    }
}

#[derive(Resource)]
pub(super) struct DenseBlockDemo {
    visit: Visit,
    stages: VecDeque<Stage>,
    start: SystemTime,
    delay: f32,
    arrival: Option<StoreyPosition>,
    waiting: bool,
    crossed: Vec<Point>,
    doors: Vec<StoreyPosition>,
    edge_crossings: Vec<[StoreyPosition; 2]>,
    blocked: BTreeSet<usize>,
    solid_siblings: BTreeSet<StoreyPosition>,
    rooms: Vec<Value>,
    kitchen_extension: Option<Value>,
    above_kitchen: Option<Value>,
    captures: Vec<Value>,
    stairs: Vec<[StoreyPosition; 2]>,
    saved: Option<StoreyPosition>,
    walked: usize,
    seams: usize,
}

impl DenseBlockDemo {
    pub(super) fn build(seed: u64) -> Option<(Sandbox, Self)> {
        let region = RegionalWorld::with_version(seed, URBAN_DENSITY_REGION_GENERATOR_VERSION)?;
        let expected = match seed {
            42 => Some(156),
            731 | 20261117 => Some(155),
            _ => None,
        };
        let visit = region
            .urban_districts()
            .iter()
            .filter_map(|site| Some((site.id, Visit::select(&region, site)?)))
            .min_by_key(|(site, visit)| {
                (
                    expected.is_some_and(|id| visit.settlement != id),
                    manhattan(region.spawn(), *site),
                    *site,
                )
            })?
            .1;
        Self::from_visit(region, visit)
    }

    pub(super) fn build_mix(seed: u64) -> Option<(Sandbox, Self)> {
        let region = RegionalWorld::with_version(
            seed,
            worldgen::regional::HOUSING_MIX_REGION_GENERATOR_VERSION,
        )?;
        let visit = housing_mix::select(&region)?;
        Self::from_visit(region, visit)
    }

    pub(super) fn build_attached(
        seed: u64,
        jogged: bool,
        compact: bool,
        row_at: Option<Point>,
    ) -> Option<(Sandbox, Self)> {
        let region = RegionalWorld::with_version(
            seed,
            if compact {
                worldgen::regional::COMPACT_ATTACHED_REGION_GENERATOR_VERSION
            } else {
                worldgen::regional::ATTACHED_HOMES_REGION_GENERATOR_VERSION
            },
        )?;
        let visit = attached::select(&region, jogged, row_at)?;
        Self::from_visit(region, visit)
    }

    fn from_visit(region: RegionalWorld, visit: Visit) -> Option<(Sandbox, Self)> {
        let world = Sandbox::from_region_at(region, visit.crossing[0])?;
        let stages = visit.script();
        Some((
            world,
            Self {
                visit,
                stages,
                start: SystemTime::now(),
                delay: 0.65,
                arrival: None,
                waiting: false,
                crossed: Vec::new(),
                doors: Vec::new(),
                edge_crossings: Vec::new(),
                blocked: BTreeSet::new(),
                solid_siblings: BTreeSet::new(),
                rooms: Vec::new(),
                kitchen_extension: None,
                above_kitchen: None,
                captures: Vec::new(),
                stairs: Vec::new(),
                saved: None,
                walked: 0,
                seams: 0,
            },
        ))
    }
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<DenseBlockDemo>>,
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
            .captures()
            .iter()
            .all(|name| finished_demo_capture(&expedition.capture_dir.join(name), demo.start))
        {
            exit.write(AppExit::Success);
        } else if demo.delay <= 0.0 {
            eprintln!("Housing walkthrough captures did not finish");
            exit.write(AppExit::error());
        }
        return;
    }
    if demo.delay > 0.0 {
        return;
    }
    if let Some(needed) = demo.arrival.take()
        && needed != position(&expedition.world)
    {
        eprintln!("Housing walkthrough did not reach {needed:?}");
        exit.write(AppExit::error());
        return;
    }
    let stage = demo.stages.pop_front();
    let result = match stage.as_ref() {
        Some(stage) => step(&mut commands, &mut expedition, &mut demo, stage),
        None => finish(&expedition, &mut demo, kit.0.name()),
    };
    if let Err(error) = result {
        eprintln!("Housing walkthrough failed at {stage:?}: {error}");
        exit.write(AppExit::error());
    }
}

fn schedule(
    demo: &mut DenseBlockDemo,
    expedition: &mut Expedition,
    to: StoreyPosition,
    path: VecDeque<Point>,
) {
    let from = expedition.world.player();
    demo.walked += path.len();
    demo.seams += std::iter::once(from)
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
    demo: &mut DenseBlockDemo,
    stage: &Stage,
) -> Result<(), &'static str> {
    let current = position(&expedition.world);
    let world = &expedition.world;
    let neighbors_open = |world: &Sandbox| {
        demo.visit
            .neighbors
            .iter()
            .any(|&door| world.door_open_at(door))
    };
    demo.delay = match *stage {
        Stage::Crossing(ref tiles) => {
            if current.level != 0
                || tiles.first() != Some(&current.point)
                || demo
                    .crossed
                    .last()
                    .is_some_and(|&point| point != current.point)
                || !tiles
                    .windows(2)
                    .all(|pair| manhattan(pair[0], pair[1]) == 1)
                || !tiles.iter().all(|&point| {
                    let public = match demo.visit.neighborhood {
                        Neighborhood::Mixed(_) | Neighborhood::Attached(_) => {
                            housing_mix::street_surface(world.tile(point).terrain)
                        }
                        Neighborhood::Dense { .. } => matches!(
                            world.urban_district_tile_at(point),
                            Some(TractTile::Sidewalk | TractTile::Path)
                        ),
                    };
                    public && world.is_walkable(point)
                })
            {
                return Err("the exact shared cross-block pedestrian route is not walkable");
            }
            if demo.crossed.is_empty() {
                demo.crossed.push(current.point);
            }
            demo.crossed.extend(&tiles[1..]);
            let arrival = grade(*tiles.last().ok_or("missing crossing end")?);
            schedule(
                demo,
                expedition,
                arrival,
                tiles[1..].iter().copied().collect(),
            );
            0.12
        }
        Stage::Frontage(index, entering) => {
            let sidewalk = match &demo.visit.neighborhood {
                Neighborhood::Mixed(pair) => pair.buildings[index].sidewalk,
                Neighborhood::Attached(_) => {
                    if index == 0 {
                        demo.visit.crossing[0]
                    } else {
                        *demo.visit.crossing.last().unwrap()
                    }
                }
                Neighborhood::Dense { .. } => return Err("missing a fitted street frontage"),
            };
            let (target, path) =
                housing_mix::frontage(world, sidewalk, demo.visit.stacks[index].approach, entering)
                    .ok_or("the path between the public sidewalk and the porch is blocked")?;
            schedule(demo, expedition, grade(target), path);
            0.12
        }
        Stage::Walk(to, area) => {
            if current.level != to.level {
                return Err("the walk tried to change floors");
            }
            let path = match area {
                Area::Public => route_between(current.point, to.point, false, |point| {
                    public(world.urban_district_tile_at(point)) && world.is_walkable(point)
                }),
                Area::Owned(index) => {
                    let stack = &demo.visit.stacks[index];
                    let floor = stack
                        .plan
                        .resolved_storeys
                        .as_deref()
                        .and_then(|plan| plan.floor(current.level))
                        .ok_or("missing scheduled floor")?;
                    route_crossings(current.point, to.point, false, |from, point| {
                        floor.cell(point).is_some() && world.can_step_between(from, point)
                    })
                }
                Area::Threshold => (manhattan(current.point, to.point) == 1
                    && world.can_step_between(current.point, to.point))
                .then(|| VecDeque::from([to.point])),
            }
            .ok_or("an expected frontage or interior route was blocked")?;
            schedule(demo, expedition, to, path);
            0.12
        }
        Stage::Siblings(index) => {
            let stack = &demo.visit.stacks[index];
            if world
                .active_interior()
                .is_none_or(|floor| floor.id != stack.plan.id)
            {
                return Err("the sibling door check needs its occupied building");
            }
            for door in stack
                .plan
                .dwellings
                .iter()
                .map(|unit| unit.entrance)
                .filter(|&door| door.level == current.level && door != stack.flat.entry.at)
            {
                if world.door_open_at(door)
                    || world.is_walkable(door.point)
                    || world.interaction_feature(door.point) != Some(Feature::Door)
                {
                    return Err("an unvisited sibling dwelling lacks a solid closed entrance");
                }
                demo.solid_siblings.insert(door);
            }
            0.0
        }
        Stage::AboveKitchen => {
            demo.above_kitchen = Some(attached::above_kitchen(&demo.visit, world)?);
            0.12
        }
        Stage::KitchenExtension(index) => {
            demo.kitchen_extension = Some(attached::verify_kitchen(&demo.visit, world, index)?);
            0.10
        }
        Stage::StreetDoor(index) => {
            attached::check_front_door(world, &demo.visit, index)?;
            demo.blocked.insert(index);
            0.10
        }
        Stage::Private(index) => {
            let flat = &demo.visit.stacks[index].flat;
            if current != flat.entry.from
                || world.door_open_at(flat.entry.at)
                || world.is_walkable(flat.entry.at.point)
                || neighbors_open(world)
                || route_between(current.point, flat.room.point, false, |point| {
                    world.is_walkable(point)
                })
                .is_some()
            {
                return Err("a private dwelling could be reached while its door was closed");
            }
            demo.blocked.insert(index);
            0.10
        }
        Stage::Gate(door) => {
            let anchor = demo.visit.stacks.iter().find_map(|stack| {
                let floor = stack.plan.resolved_storeys.as_ref()?.floor(current.level)?;
                let edge = floor.edge_between(door.from.point, door.at.point)?;
                match edge.kind {
                    worldgen::storeys::FloorEdgeKind::Door { anchor } => Some(StoreyPosition {
                        point: anchor,
                        level: current.level,
                    }),
                    _ => None,
                }
            });
            let saved_door = anchor.unwrap_or(door.at);
            if current != door.from
                || current.level != door.at.level
                || manhattan(current.point, door.at.point) != 1
                || world.door_open_at(saved_door)
                || world.interaction_feature_between(door.from.point, door.at.point)
                    != Some(Feature::Door)
                || interact(expedition, door.at.point) != ActionResult::DoorOpened
                || !expedition.world.door_open_at(saved_door)
                || neighbors_open(&expedition.world)
            {
                return Err("one doorway failed or affected a neighboring private entrance");
            }
            if anchor.is_some() {
                demo.edge_crossings.push([door.from, door.at]);
            }
            demo.doors.push(saved_door);
            0.18
        }
        Stage::Observe(index) => {
            let stack = &demo.visit.stacks[index];
            let flat = &stack.flat;
            if current != flat.room
                || world.active_interior().is_none_or(|interior| {
                    interior.id != stack.plan.id
                        || interior
                            .floor(current.level)
                            .and_then(|floor| floor.cell(current.point))
                            != Some(FloorCellKind::Room(flat.kind))
                })
                || world.is_walkable(flat.fixture)
                || neighbors_open(world)
            {
                return Err("the visit missed its furnished private room");
            }
            let mut room = json!({"building":stack.plan.id, "privateEntrance":flat.entry.at,
                "room":format!("{:?}",flat.kind), "point":current, "solidFixture":flat.fixture});
            if let Some(donor) = flat.donor {
                room["donor"] = json!(donor);
            }
            demo.rooms.push(room);
            0.10
        }
        Stage::Stair(index, up) => {
            let stair = demo.visit.stacks[index]
                .stairs
                .ok_or("missing planned stair")?;
            let (before, after) = if up {
                (stair.lower, stair.upper)
            } else {
                (stair.upper, stair.lower)
            };
            if current != before
                || !begin_stair(expedition, up)
                || position(&expedition.world) != after
            {
                return Err("the stair did not lead to the scheduled floor");
            }
            expedition.camera_focus = None;
            demo.stairs.push([before, after]);
            0.15
        }
        Stage::Save => {
            let byte_before = world
                .to_json()
                .map_err(|_| "cannot serialize the dense-block checkpoint")?;
            if !save_expedition(expedition)
                || !restore(commands, expedition)
                || position(&expedition.world) != current
                || !expedition
                    .world
                    .to_json()
                    .is_ok_and(|after| after == byte_before)
                || demo
                    .doors
                    .iter()
                    .any(|&door| !expedition.world.door_open_at(door))
                || neighbors_open(&expedition.world)
            {
                return Err("the private landing or open door states did not survive exact reload");
            }
            demo.saved = Some(current);
            0.42
        }
        Stage::Frame(index) => {
            frame(expedition, &demo.visit, index);
            0.85
        }
        Stage::Still(index) => {
            let name = demo.visit.captures()[index];
            // Sample the exact final pose after the smooth camera move.
            expedition.camera_snap = true;
            capture_frame(commands, expedition, name);
            demo.captures
                .push(json!({"image": name, "position": current}));
            0.24
        }
    };
    Ok(())
}

fn frame(expedition: &mut Expedition, visit: &Visit, index: usize) {
    let actor = ground(expedition.world.player());
    let overview = ground(visit.min).midpoint(ground(visit.max));
    let [first, second] = &visit.stacks;
    let (focus, zoom, caption) = if let Neighborhood::Mixed(pair) = &visit.neighborhood {
        housing_mix::frame(visit, pair, actor, index)
    } else if let Neighborhood::Attached(_) = &visit.neighborhood {
        attached::frame(visit, actor, index)
    } else {
        match index {
            0 => (
                actor.lerp(overview, 0.44),
                4.25,
                "A public path crosses the block behind two apartment buildings.",
            ),
            1 => (
                actor.lerp(ground(first.plan.id), 0.58),
                1.84,
                "The first building has its own entrance from the public sidewalk.",
            ),
            2 => (
                actor.lerp(ground(first.flat.entry.at.point), 0.38),
                1.36,
                "The closed private door separated this ground-floor home from the stair hall.",
            ),
            3 => (
                actor.lerp(ground(second.plan.id), 0.57),
                1.84,
                "The second building has a separate street entrance and stair.",
            ),
            4 => (
                actor.lerp(ground(second.flat.entry.at.point), 0.50),
                1.25,
                "The upper landing serves separately closed dwelling doors.",
            ),
            5 => (
                actor.lerp(ground(second.flat.entry.at.point), 0.40),
                1.36,
                "The checkpoint restored the upstairs room and every door opened on the route.",
            ),
            _ => (
                actor.lerp(overview, 0.19),
                2.45,
                "Back on the public sidewalk after the shared path and both entrances.",
            ),
        }
    };
    let focus = focus + Vec3::Y * explorer_elevation(&expedition.world);
    expedition.zoom = resident_zoom(expedition.world.player(), focus, zoom).max(0.6);
    expedition.camera_focus = Some(focus);
    expedition.status = caption.into();
}

fn finish(
    expedition: &Expedition,
    demo: &mut DenseBlockDemo,
    kit: &str,
) -> Result<(), &'static str> {
    let world = &expedition.world;
    let ending = grade(
        *demo
            .visit
            .crossing
            .last()
            .ok_or("missing sidewalk endpoint")?,
    );
    if position(world) != ending
        || world.active_interior().is_some()
        || demo.crossed != demo.visit.crossing
        || demo.blocked != BTreeSet::from([0, 1])
        || demo.rooms.len() != 2
        || demo.stairs.len()
            != 2 * demo
                .visit
                .stacks
                .iter()
                .filter(|stack| stack.stairs.is_some())
                .count()
        || demo.saved.is_none()
        || demo.captures.len() != demo.visit.captures().len()
        || demo
            .visit
            .neighbors
            .iter()
            .any(|&door| world.door_open_at(door))
    {
        return Err(
            "the native crossing, stairs, private rooms, or checkpoint proof is incomplete",
        );
    }
    let mut report = json!({
        "seed":world.seed(), "generator":world.generation_version(), "kit":kit,
        "settlement":demo.visit.settlement,
        "stacks":demo.visit.stacks.iter().map(|stack| json!({
            "entrance":stack.plan.id, "publicApproach":stack.approach,
            "storeys":stack.plan.storeys, "dwellings":stack.plan.dwellings.len(),
            "visitedPrivateDoor":stack.flat.entry.at,
        })).collect::<Vec<_>>(),
        "exactPublicCrossing":demo.crossed, "crossingMetres":demo.crossed.len() - 1,
        "bothPrivateDoorsBlockedBeforeOpening":true, "unvisitedDwellingsLeftClosed":demo.visit.neighbors,
        "rooms":demo.rooms, "openedDoors":demo.doors, "stairs":demo.stairs, "restored":demo.saved,
        "checkpointByteIdentical":true, "walkingSteps":demo.walked, "chunkBoundarySteps":demo.seams,
        "captures":demo.captures, "returnedToPublicSidewalk":ending,
    });
    let report_name = match &demo.visit.neighborhood {
        Neighborhood::Dense { site, block, area } => {
            report["site"] = json!(site);
            report["block"] = json!(block);
            report["buildingFootprintM2"] = json!(area[0]);
            report["streetFaceM2"] = json!(area[1]);
            "dense-block-report.json"
        }
        Neighborhood::Attached(group) => {
            attached::report(&mut report, group, world)?;
            report["visitedKitchenExtension"] = json!(demo.kitchen_extension);
            if !demo.edge_crossings.is_empty() {
                report["roomAboveKitchen"] = json!(demo.above_kitchen);
                report["openedCrossings"] = json!(demo.edge_crossings);
                "compact-row-report.json"
            } else {
                "attached-homes-report.json"
            }
        }
        Neighborhood::Mixed(pair) => {
            housing_mix::report(&mut report, pair);
            report["solidClosedSiblingDoorsOnVisitedFloors"] = json!(demo.solid_siblings);
            "housing-mix-report.json"
        }
    };
    fs::write(expedition.capture_dir.join(report_name), report.to_string())
        .map_err(|_| "cannot write housing walkthrough report")?;
    demo.waiting = true;
    demo.delay = 10.0;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metro_seed_42_constructs_both_flat_visits_through_private_inner_doors() {
        let (world, demo) = DenseBlockDemo::build(42).expect("fitted seed 42 walkthrough");
        assert_eq!(
            world.generation_version(),
            URBAN_DENSITY_REGION_GENERATOR_VERSION
        );
        assert_eq!(demo.visit.settlement, 156);
        assert!(matches!(
            demo.visit.neighborhood,
            Neighborhood::Dense { block: 0, .. }
        ));
        assert_eq!(demo.visit.crossing.len() - 1, 97);
        assert_eq!(
            BTreeSet::from(demo.visit.stacks.each_ref().map(|stack| stack.plan.id)),
            BTreeSet::from([Point::new(76538, -232362), Point::new(76538, -232395)])
        );
        assert_eq!(demo.visit.neighbors.len(), 6);
        for (index, stack) in demo.visit.stacks.iter().enumerate() {
            let flat = &stack.flat;
            assert_eq!(flat.entry.at.level, index as i8);
            assert!(
                !flat.internal.is_empty(),
                "the route should open a door within the selected flat"
            );
            assert!(
                !flat
                    .internal
                    .iter()
                    .any(|door| demo.visit.neighbors.contains(&door.at))
            );
            assert!(
                demo.stages
                    .iter()
                    .any(|stage| matches!(stage, Stage::Private(door) if *door == index))
            );
        }
    }
}
