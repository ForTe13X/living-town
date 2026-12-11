//! A native walk through three different compact home programs on one public road.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    time::SystemTime,
};

use bevy::prelude::*;
use serde_json::{Value, json};
use worldgen::{
    Feature, Point, PropRole, PropSlot, RoomKind, Terrain,
    regional::{
        CompactHouseFamily, FRINGE_REGION_GENERATOR_VERSION, FringeSite, FringeTile, RegionalWorld,
    },
    storeys::{
        BuildingStoreys, FloorCellKind, FloorPlan, StairFlight, StoreyPosition, plan_building,
    },
};

use super::{
    ActionResult, ActiveKit, CAMERA_OFFSET, CAPTURE_HEIGHT, CAPTURE_WIDTH, Expedition, Sandbox,
    VIEW_HEIGHT, begin_stair, capture_frame, explorer_elevation, finished_demo_capture, ground,
    interact, manhattan, resident_zoom, restore, route_between, save_expedition,
};

const FAMILIES: [CompactHouseFamily; 3] = [
    CompactHouseFamily::EntryHall,
    CompactHouseFamily::LivingEntry,
    CompactHouseFamily::TwoStorey,
];
const MAX_ROAD_LEG: u32 = 170;

#[derive(Clone, Copy, Debug)]
enum View {
    Street,
    Hall,
    LivingExterior,
    Living,
    StackExterior,
    Service,
    KitchenYard,
    KitchenThreshold,
    RestoredBedroom,
    Return,
}

impl View {
    const ALL: [Self; 10] = [
        Self::Street,
        Self::Hall,
        Self::LivingExterior,
        Self::Living,
        Self::StackExterior,
        Self::Service,
        Self::KitchenYard,
        Self::KitchenThreshold,
        Self::RestoredBedroom,
        Self::Return,
    ];

    fn file(self) -> &'static str {
        match self {
            Self::Street => "01-compact-road-and-homes.png",
            Self::Hall => "02-compact-entry-hall.png",
            Self::LivingExterior => "03-compact-living-entry-exterior.png",
            Self::Living => "04-compact-living-entry.png",
            Self::StackExterior => "05-compact-two-storey-exterior.png",
            Self::Service => "06-compact-two-storey-service.png",
            Self::KitchenYard => "07-compact-kitchen-yard.png",
            Self::KitchenThreshold => "08-compact-kitchen-threshold.png",
            Self::RestoredBedroom => "09-compact-restored-bedroom.png",
            Self::Return => "10-compact-back-to-the-road.png",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Threshold {
    approach: StoreyPosition,
    door: StoreyPosition,
}

#[derive(Clone, Copy, Debug)]
struct RoomUse {
    position: StoreyPosition,
    function: RoomKind,
    fixture: PropSlot,
}

struct Leg {
    end: StoreyPosition,
    doors: Vec<Threshold>,
}

struct RoomVisit {
    leg: Leg,
    use_at: RoomUse,
}

struct UpAndDown {
    stair: StairFlight,
    lower: Leg,
    upper: RoomVisit,
}

struct Home {
    site: FringeSite,
    family: CompactHouseFamily,
    entrance: Threshold,
    first: StoreyPosition,
    first_function: RoomKind,
    rooms: Vec<RoomVisit>,
    structure: BuildingStoreys,
}

struct Neighborhood {
    homes: [Home; 3],
    road: [VecDeque<Point>; 2],
    stairs: UpAndDown,
    yard: YardVisit,
}

struct YardVisit {
    inside: Leg,
    door: StoreyPosition,
    outside: StoreyPosition,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Walk(usize, StoreyPosition),
    Road(usize),
    Door(Threshold),
    FirstRoom(usize),
    Room(usize, RoomUse),
    Stair(bool),
    SaveReload,
    CheckYard,
    Frame(View),
    Capture(View),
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

fn adjacent(point: Point) -> impl Iterator<Item = Point> {
    [(1, 0), (0, 1), (-1, 0), (0, -1)]
        .map(move |(x, y)| Point::new(point.x + x, point.y + y))
        .into_iter()
}

fn is_road(terrain: Terrain) -> bool {
    matches!(terrain, Terrain::Road | Terrain::Bridge)
}

fn public_leg(
    world: &RegionalWorld,
    archive: &RegionalWorld,
    from: Point,
    to: Point,
) -> Option<VecDeque<Point>> {
    let unchanged = |point| {
        let tile = world.tile(point);
        is_road(tile.terrain) && tile.walkable() && archive.tile(point) == tile
    };
    if from == to || !unchanged(from) || !unchanged(to) {
        return None;
    }
    let path = route_between(from, to, false, unchanged)?;
    (path.len() <= MAX_ROAD_LEG as usize).then_some(path)
}

fn floor_leg(floor: &FloorPlan, from: Point, to: Point) -> Option<(Leg, VecDeque<Point>)> {
    let path = route_between(from, to, false, |point| {
        floor.cell(point).is_some_and(FloorCellKind::walkable)
            && floor.props.iter().all(|prop| prop.point != point)
    })?;
    let at = |point| StoreyPosition {
        point,
        level: floor.level,
    };
    let doors = std::iter::once(from)
        .chain(path.iter().copied())
        .zip(path.iter().copied())
        .filter(|&(_, point)| floor.cell(point) == Some(FloorCellKind::Door))
        .map(|(from, door)| Threshold {
            approach: at(from),
            door: at(door),
        })
        .collect();
    Some((Leg { end: at(to), doors }, path))
}

fn find_use(
    floor: &FloorPlan,
    from: Point,
    function: RoomKind,
    through_passage: bool,
) -> Option<RoomVisit> {
    let kind = FloorCellKind::Room(function);
    let preferred = match function {
        RoomKind::Rest => PropRole::Cot,
        RoomKind::Living => PropRole::Table,
        RoomKind::Kitchen | RoomKind::Bath => PropRole::Counter,
        _ => return None,
    };
    let mut spots = Vec::new();
    for &fixture in floor
        .props
        .iter()
        .filter(|prop| floor.cell(prop.point) == Some(kind))
    {
        for to in adjacent(fixture.point).filter(|&point| floor.cell(point) == Some(kind)) {
            spots.push((to, fixture));
        }
    }
    spots.sort_unstable_by_key(|&(point, fixture)| {
        (
            fixture.role != preferred,
            manhattan(from, point),
            point,
            fixture.point,
        )
    });
    for (point, fixture) in spots {
        let Some((leg, path)) = floor_leg(floor, from, point) else {
            continue;
        };
        if through_passage
            && (!path.iter().any(|&point| {
                floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Circulation))
            }) || leg.doors.is_empty())
        {
            continue;
        }
        return Some(RoomVisit {
            use_at: RoomUse {
                position: leg.end,
                function,
                fixture,
            },
            leg,
        });
    }
    None
}

fn select_home(
    world: &RegionalWorld,
    site: FringeSite,
    family: CompactHouseFamily,
) -> Option<Home> {
    let [x, y] = site.forward;
    let threshold = Point::new(site.id.x - x, site.id.y - y);
    let first = grade(Point::new(site.id.x + x, site.id.y + y));
    let plan = world.fringe_house_plan(site.id)?;
    let structure = plan_building(&plan);
    let floor = structure.floor(0)?;
    let FloorCellKind::Room(first_function) = floor.cell(first.point)? else {
        return None;
    };
    let storeys = if family == CompactHouseFamily::TwoStorey {
        2
    } else {
        1
    };
    if structure.above_ground_floors() != storeys
        || plan.dwellings.len() != 1
        || world.tile(site.id).feature != Some(Feature::Door)
        || floor.cell(site.id) != Some(FloorCellKind::Door)
        || floor.props.iter().any(|prop| prop.point == first.point)
        || site.tile(threshold) != Some(FringeTile::Drive)
    {
        return None;
    }
    route_between(site.access, threshold, false, |point| {
        site.tile(point) == Some(FringeTile::Drive) && world.tile(point).walkable()
    })?;
    let rooms = match family {
        CompactHouseFamily::EntryHall if first_function == RoomKind::Circulation => {
            let private = find_use(floor, first.point, RoomKind::Rest, false)?;
            if private.leg.doors.is_empty() {
                return None;
            }
            vec![private]
        }
        CompactHouseFamily::LivingEntry if first_function == RoomKind::Living => {
            let public = find_use(floor, first.point, RoomKind::Living, false)?;
            let private = find_use(floor, public.use_at.position.point, RoomKind::Bath, true)?;
            vec![public, private]
        }
        CompactHouseFamily::TwoStorey => {
            vec![find_use(floor, first.point, RoomKind::Kitchen, false)?]
        }
        _ => return None,
    };
    Some(Home {
        site,
        family,
        entrance: Threshold {
            approach: grade(threshold),
            door: grade(site.id),
        },
        first,
        first_function,
        rooms,
        structure,
    })
}

fn select_stair(home: &Home) -> Option<UpAndDown> {
    let stair = home
        .structure
        .stairs
        .iter()
        .copied()
        .find(|flight| flight.lower.level == 0 && flight.upper.level == 1)?;
    let ground = home.structure.floor(0)?;
    let upper = home.structure.floor(stair.upper.level)?;
    let start = home.rooms.last()?.use_at.position.point;
    let (lower, _) = floor_leg(ground, start, stair.lower.point)?;
    if !stair
        .treads
        .iter()
        .all(|&point| upper.cell(point) == Some(FloorCellKind::Opening))
    {
        return None;
    }
    let upstairs = find_use(upper, stair.upper.point, RoomKind::Rest, false)?;
    (!upstairs.leg.doors.is_empty()).then_some(UpAndDown {
        stair,
        lower,
        upper: upstairs,
    })
}

fn select_yard(world: &RegionalWorld, home: &Home) -> Option<YardVisit> {
    let door = home.site.kitchen_yard_door()?;
    let outside = home.site.kitchen_yard_approach()?;
    let floor = home.structure.floor(0)?;
    let kitchen = Point::new(door.x * 2 - outside.x, door.y * 2 - outside.y);
    if floor.cell(kitchen) != Some(FloorCellKind::Room(RoomKind::Kitchen))
        || home.site.tile(outside) != Some(FringeTile::Lawn)
        || !world.tile(outside).walkable()
    {
        return None;
    }
    let (inside, _) = floor_leg(floor, home.rooms.first()?.use_at.position.point, kitchen)?;
    Some(YardVisit {
        inside,
        door: grade(door),
        outside: grade(outside),
    })
}

fn choose(world: &RegionalWorld, archive: &RegionalWorld) -> Option<Neighborhood> {
    let mut by_road = BTreeMap::<_, [Vec<FringeSite>; 3]>::new();
    for &site in world.fringe_sites() {
        if let Some(family) = site.compact_family()
            && let Some(index) = FAMILIES.iter().position(|&target| target == family)
        {
            by_road.entry(site.road).or_default()[index].push(site);
        }
    }
    let mut candidates = Vec::new();
    for [hall, living, two_storey] in by_road.into_values() {
        for middle in living {
            for &first in &hall {
                let a = manhattan(first.access, middle.access);
                if !(1..=MAX_ROAD_LEG).contains(&a) {
                    continue;
                }
                for &last in &two_storey {
                    let (Some(door), Some(yard)) =
                        (last.kitchen_yard_door(), last.kitchen_yard_approach())
                    else {
                        continue;
                    };
                    let b = manhattan(middle.access, last.access);
                    if (1..=MAX_ROAD_LEG).contains(&b) {
                        let same =
                            first.cluster == middle.cluster && middle.cluster == last.cluster;
                        let visible = [first, middle, last]
                            .iter()
                            .filter(|site| site.forward.iter().sum::<i32>() < 0)
                            .count();
                        let order = (
                            !same,
                            !(yard.x > door.x || yard.y > door.y),
                            std::cmp::Reverse(visible),
                            a + b,
                            manhattan(world.spawn(), first.access),
                            first.id,
                            middle.id,
                            last.id,
                        );
                        candidates.push((order, [first, middle, last]));
                    }
                }
            }
        }
    }
    candidates.sort_unstable_by_key(|(order, _)| *order);
    candidates
        .into_iter()
        .find_map(|(_, [first, second, third])| {
            let homes = [
                select_home(world, first, FAMILIES[0])?,
                select_home(world, second, FAMILIES[1])?,
                select_home(world, third, FAMILIES[2])?,
            ];
            let stairs = select_stair(&homes[2])?;
            let yard = select_yard(world, &homes[2])?;
            let road = [
                public_leg(world, archive, first.access, second.access)?,
                public_leg(world, archive, second.access, third.access)?,
            ];
            Some(Neighborhood {
                homes,
                road,
                stairs,
                yard,
            })
        })
}

fn append_leg(stages: &mut VecDeque<Stage>, home: usize, leg: &Leg) {
    for &threshold in &leg.doors {
        stages.extend([
            Stage::Walk(home, threshold.approach),
            Stage::Door(threshold),
        ]);
    }
    stages.push_back(Stage::Walk(home, leg.end));
}

fn script(visit: &Neighborhood) -> VecDeque<Stage> {
    use Stage::{Capture, Door, FirstRoom, Frame, Road, Room, SaveReload, Stair, Walk};
    let mut stages = VecDeque::new();
    for (index, home) in visit.homes.iter().enumerate() {
        let site = home.site;
        let midpoint = Point::new(
            site.access.x.midpoint(site.id.x),
            site.access.y.midpoint(site.id.y),
        );
        let exterior = [View::Street, View::LivingExterior, View::StackExterior][index];
        stages.extend([
            Walk(index, grade(midpoint)),
            Frame(exterior),
            Capture(exterior),
        ]);
        stages.extend([
            Walk(index, home.entrance.approach),
            Door(home.entrance),
            Walk(index, home.first),
            FirstRoom(index),
        ]);
        if index == 0 {
            stages.extend([Frame(View::Hall), Capture(View::Hall)]);
        }
        for (room, stop) in home.rooms.iter().enumerate() {
            append_leg(&mut stages, index, &stop.leg);
            stages.push_back(Room(index, stop.use_at));
            if index == 1 && room == 0 {
                stages.extend([Frame(View::Living), Capture(View::Living)]);
            }
        }
        if index == 2 {
            stages.extend([Frame(View::Service), Capture(View::Service)]);
            let yard = &visit.yard;
            append_leg(&mut stages, index, &yard.inside);
            stages.extend([
                Door(Threshold {
                    approach: yard.inside.end,
                    door: yard.door,
                }),
                Walk(index, yard.outside),
                Stage::CheckYard,
                Frame(View::KitchenYard),
                Capture(View::KitchenYard),
                Walk(index, yard.inside.end),
                Frame(View::KitchenThreshold),
                Capture(View::KitchenThreshold),
            ]);
            let upstairs = &visit.stairs;
            append_leg(&mut stages, index, &upstairs.lower);
            stages.push_back(Stair(true));
            append_leg(&mut stages, index, &upstairs.upper.leg);
            stages.extend([
                Room(index, upstairs.upper.use_at),
                SaveReload,
                Frame(View::RestoredBedroom),
                Capture(View::RestoredBedroom),
                Walk(index, upstairs.stair.upper),
                Stair(false),
            ]);
        }
        stages.extend([
            Walk(index, home.first),
            Walk(index, home.entrance.approach),
            Walk(index, grade(home.site.access)),
        ]);
        if index < visit.road.len() {
            stages.push_back(Road(index));
        }
    }
    stages.extend([Frame(View::Return), Capture(View::Return)]);
    stages
}

#[derive(Resource)]
pub(super) struct CompactDemo {
    visit: Neighborhood,
    stages: VecDeque<Stage>,
    expected: VecDeque<Point>,
    walk: Vec<StoreyPosition>,
    first_checks: BTreeSet<usize>,
    doors: BTreeSet<StoreyPosition>,
    rooms: Vec<(usize, RoomUse)>,
    stairs: Vec<[StoreyPosition; 2]>,
    saved: Option<(StoreyPosition, usize)>,
    views: Vec<Value>,
    started: SystemTime,
    delay: f32,
    waiting: bool,
}

impl CompactDemo {
    pub(super) fn build(seed: u64) -> Option<(Sandbox, Self)> {
        let archive = RegionalWorld::with_version(seed, FRINGE_REGION_GENERATOR_VERSION)?;
        let mut selected = None;
        let world = Sandbox::new_region_at(seed, |region| {
            selected = choose(region, &archive);
            Some(selected.as_ref()?.homes[0].site.access)
        })?;
        let visit = selected?;
        let stages = script(&visit);
        let start = position(&world);
        Some((
            world,
            Self {
                visit,
                stages,
                expected: VecDeque::new(),
                walk: vec![start],
                first_checks: BTreeSet::new(),
                doors: BTreeSet::new(),
                rooms: Vec::new(),
                stairs: Vec::new(),
                saved: None,
                views: Vec::new(),
                started: SystemTime::now(),
                delay: 1.0,
                waiting: false,
            },
        ))
    }

    fn observe_walk(&mut self, world: &Sandbox) -> Result<(), &'static str> {
        let previous = *self.walk.last().expect("recorded street start");
        let next = position(world);
        if next != previous {
            if next.level != previous.level
                || manhattan(previous.point, next.point) != 1
                || self.expected.pop_front() != Some(next.point)
            {
                return Err("movement diverged from the cardinal route");
            }
            self.walk.push(next);
        }
        Ok(())
    }
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<CompactDemo>>,
    mut expedition: ResMut<Expedition>,
    kit: Res<ActiveKit>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else { return };
    if let Err(error) = demo.observe_walk(&expedition.world) {
        eprintln!("Compact walk movement failed: {error}");
        exit.write(AppExit::error());
        return;
    }
    if !expedition.path.is_empty() || expedition.stair_motion.is_some() {
        return;
    }
    if !demo.expected.is_empty() {
        eprintln!("The compact walk stopped before reaching its destination");
        exit.write(AppExit::error());
        return;
    }
    demo.delay -= time.delta_secs();
    if demo.waiting {
        if View::ALL.into_iter().all(|view| {
            finished_demo_capture(&expedition.capture_dir.join(view.file()), demo.started)
        }) {
            exit.write(AppExit::Success);
        } else if demo.delay <= 0.0 {
            eprintln!("The compact walk captures did not finish");
            exit.write(AppExit::error());
        }
        return;
    }
    if demo.delay > 0.0 {
        return;
    }
    let stage = demo.stages.pop_front();
    let result = if let Some(stage) = stage {
        take_stage(&mut commands, &mut expedition, &mut demo, stage)
    } else {
        finish(&expedition, &mut demo, kit.0.name())
    };
    if let Err(error) = result {
        eprintln!("Compact walk failed at {stage:?}: {error}");
        exit.write(AppExit::error());
    }
}

fn walk_at(
    home: &Home,
    world: &Sandbox,
    target: StoreyPosition,
    yard: StoreyPosition,
) -> Option<VecDeque<Point>> {
    if world.player_level() != target.level {
        return None;
    }
    route_between(world.player(), target.point, false, |point| {
        (target.level != 0
            || point == home.site.access
            || (point == yard.point && target == yard)
            || matches!(
                home.site.tile(point),
                Some(FringeTile::Drive | FringeTile::Door | FringeTile::Floor)
            ))
            && world.is_walkable(point)
    })
}

fn blocked_step(world: &mut Sandbox, blocked: Point) -> bool {
    let from = position(world);
    manhattan(from.point, blocked) == 1
        && !world.is_walkable(blocked)
        && !world.step(blocked.x - from.point.x, blocked.y - from.point.y)
        && position(world) == from
}

fn take_stage(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut CompactDemo,
    stage: Stage,
) -> Result<(), &'static str> {
    let visit = &demo.visit;
    let player = position(&expedition.world);
    demo.delay = match stage {
        Stage::Walk(index, target) => {
            let path = walk_at(
                &visit.homes[index],
                &expedition.world,
                target,
                visit.yard.outside,
            )
            .ok_or("the driveway or home route was blocked")?;
            demo.expected.clone_from(&path);
            expedition.path = path;
            0.08
        }
        Stage::Road(index) => {
            let path = &visit.road[index];
            if player != grade(visit.homes[index].site.access)
                || expedition.world.active_interior().is_some()
                || !path.iter().all(|&point| {
                    is_road(expedition.world.tile(point).terrain)
                        && expedition.world.is_walkable(point)
                })
            {
                return Err("the public road no longer connected the selected curbs");
            }
            demo.expected.clone_from(path);
            expedition.path.clone_from(path);
            expedition.camera_focus = None;
            expedition.zoom = 1.45;
            expedition.status = "Following the public road to the next house.".into();
            0.15
        }
        Stage::Door(threshold) => {
            if player != threshold.approach
                || expedition.world.interaction_feature(threshold.door.point) != Some(Feature::Door)
            {
                return Err("could not reach the intended door from its approach");
            }
            if demo.doors.contains(&threshold.door) {
                if !expedition.world.door_open_at(threshold.door) {
                    return Err("a previously opened door was closed");
                }
            } else {
                if expedition.world.door_open_at(threshold.door)
                    || !blocked_step(&mut expedition.world, threshold.door.point)
                    || interact(expedition, threshold.door.point) != ActionResult::DoorOpened
                    || !expedition.world.is_walkable(threshold.door.point)
                {
                    return Err("door did not block while shut and yield to ordinary interaction");
                }
                demo.doors.insert(threshold.door);
            }
            0.14
        }
        Stage::FirstRoom(index) => {
            let home = &visit.homes[index];
            if player != home.first
                || expedition.world.active_interior() != Some(&home.structure)
                || home
                    .structure
                    .floor(0)
                    .and_then(|floor| floor.cell(player.point))
                    != Some(FloorCellKind::Room(home.first_function))
                || !demo
                    .walk
                    .ends_with(&[home.entrance.approach, home.entrance.door, home.first])
            {
                return Err("the front threshold did not lead to its declared first room");
            }
            demo.first_checks.insert(index);
            0.20
        }
        Stage::Room(index, inspected) => {
            let home = &visit.homes[index];
            let floor = home
                .structure
                .floor(player.level)
                .ok_or("missing inspected floor")?;
            if player != inspected.position
                || expedition.world.active_interior() != Some(&home.structure)
                || floor.cell(player.point) != Some(FloorCellKind::Room(inspected.function))
                || !floor.props.contains(&inspected.fixture)
                || !blocked_step(&mut expedition.world, inspected.fixture.point)
            {
                return Err("the typed room or its fixture clearance did not match the plan");
            }
            demo.rooms.push((index, inspected));
            0.21
        }
        Stage::Stair(up) => {
            let home = &visit.homes[2];
            let stair = visit.stairs.stair;
            let (from, to) = if up {
                (stair.lower, stair.upper)
            } else {
                (stair.upper, stair.lower)
            };
            if from != player
                || expedition.world.stair_destination(up) != Some(to)
                || !begin_stair(expedition, up)
                || position(&expedition.world) != to
                || expedition.world.active_interior() != Some(&home.structure)
            {
                return Err("the ordinary stairs did not reach the resolved landing");
            }
            if up
                && !stair
                    .treads
                    .iter()
                    .all(|&point| !expedition.world.is_walkable(point))
            {
                return Err("the stair opening admitted ordinary upper-floor movement");
            }
            demo.stairs.push([from, to]);
            demo.walk.push(to);
            0.24
        }
        Stage::CheckYard => {
            let yard = &visit.yard;
            if player != yard.outside
                || expedition.world.active_interior().is_some()
                || !demo
                    .walk
                    .ends_with(&[yard.inside.end, yard.door, yard.outside])
                || interact(expedition, yard.door.point) != ActionResult::DoorClosed
                || !blocked_step(&mut expedition.world, yard.door.point)
                || interact(expedition, yard.door.point) != ActionResult::DoorOpened
            {
                return Err(
                    "the outside kitchen threshold did not close, block and reopen from the lawn",
                );
            }
            0.20
        }
        Stage::SaveReload => {
            let checkpoint = expedition
                .world
                .to_json()
                .map_err(|_| "could not serialize upstairs")?;
            let inspected = visit.stairs.upper.use_at;
            if player != inspected.position
                || !save_expedition(expedition)
                || !restore(commands, expedition)
                || expedition.world.to_json().ok().as_ref() != Some(&checkpoint)
                || position(&expedition.world) != player
                || expedition.world.active_interior() != Some(&visit.homes[2].structure)
                || demo
                    .doors
                    .iter()
                    .any(|&door| !expedition.world.door_open_at(door))
                || !blocked_step(&mut expedition.world, inspected.fixture.point)
                || visit
                    .homes
                    .iter()
                    .any(|home| expedition.world.fringe_site_at(home.site.id) != Some(home.site))
            {
                return Err(
                    "reload failed to restore the signed upstairs room, doors, fixtures, and three parcels",
                );
            }
            demo.saved = Some((player, checkpoint.len()));
            0.70
        }
        Stage::Frame(view) => {
            frame(expedition, visit, view);
            0.9
        }
        Stage::Capture(view) => {
            capture_frame(commands, expedition, view.file());
            demo.views.push(json!({
                "image": view.file(), "position": player, "cameraScale": expedition.camera_scale,
                "heightM": explorer_elevation(&expedition.world),
                "cameraFocus": expedition.camera_focus.map(|focus| [focus.x, focus.y, focus.z]),
            }));
            0.3
        }
    };
    Ok(())
}

fn frame(expedition: &mut Expedition, visit: &Neighborhood, view: View) {
    let [hall, living, two_storey] = &visit.homes;
    let exterior = |home: &Home, include_curb, caption| {
        let (focus, zoom) = exterior_camera(home, include_curb);
        (focus, zoom, caption)
    };
    let (focus, zoom, caption) = match view {
        View::Street => exterior(hall, true, "Walk up the drive to the first home."),
        View::LivingExterior => exterior(
            living,
            false,
            "The next driveway leads to a single-storey home.",
        ),
        View::StackExterior => exterior(
            two_storey,
            false,
            "The third home has a smaller upper floor.",
        ),
        View::Hall => (
            interior_camera(hall, 0),
            1.16,
            "The front door opens into a hall. A separate door serves the bedroom.",
        ),
        View::Living => (
            interior_camera(living, 0),
            1.16,
            "Here the front door opens into the living room. The bathroom is off the side passage.",
        ),
        View::Service => (
            ground(two_storey.rooms[0].use_at.position.point)
                .lerp(ground(two_storey.first.point), 0.23),
            1.05,
            "The two-storey home has a separate kitchen off the ground-floor corridor.",
        ),
        View::KitchenYard => (
            ground(visit.yard.outside.point).lerp(interior_camera(two_storey, 0), 0.23),
            1.20,
            "The kitchen door opens onto the lawn.",
        ),
        View::KitchenThreshold => (
            ground(visit.yard.door.point)
                .lerp(ground(two_storey.rooms[0].use_at.position.point), 0.44),
            0.96,
            "Step back through the same door to reach the kitchen and stairs.",
        ),
        View::RestoredBedroom => (
            ground(visit.stairs.upper.use_at.position.point)
                .lerp(ground(visit.stairs.stair.upper.point), 0.24)
                + Vec3::Y * explorer_elevation(&expedition.world),
            0.92,
            "The save restored the upstairs bedroom and the doors opened in all three houses.",
        ),
        View::Return => (
            ground(two_storey.site.access).lerp(ground(two_storey.site.id), 0.61),
            2.32,
            "The staircase and driveway lead back to the same public road.",
        ),
    };
    expedition.camera_focus = Some(focus);
    expedition.zoom = resident_zoom(expedition.world.player(), focus, zoom);
    expedition.status = caption.into();
}

fn interior_camera(home: &Home, level: i8) -> Vec3 {
    let floor = home.structure.floor(level).unwrap();
    let (lo, hi) = floor.cells.iter().map(|cell| ground(cell.point)).fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    );
    lo.midpoint(hi)
}

// Frame each actual roof and, on arrival, the road shoulder in camera space.
fn exterior_camera(home: &Home, include_curb: bool) -> (Vec3, f32) {
    let view = CAMERA_OFFSET.normalize();
    let right = Vec3::Y.cross(view).normalize();
    let up = view.cross(right);
    let pivot = ground(home.site.id);
    let height = 2.42 * home.structure.above_ground_floors() as f32 + 2.8;
    let mut min = Vec2::splat(f32::MAX);
    let mut max = Vec2::splat(f32::MIN);
    let mut include = |p: Vec3| {
        let offset = p - pivot;
        let projected = Vec2::new(offset.dot(right), offset.dot(up));
        min = min.min(projected);
        max = max.max(projected);
    };
    for cell in &home.structure.floor(0).unwrap().cells {
        include(ground(cell.point));
        include(ground(cell.point) + Vec3::Y * height);
    }
    if include_curb {
        include(ground(home.site.access));
    }
    let center = min.midpoint(max);
    let horizontal_up = Vec3::new(up.x, 0.0, up.z);
    let focus =
        pivot + right * center.x + horizontal_up * (center.y / horizontal_up.length_squared());
    let size = max - min + Vec2::splat(4.0);
    let aspect = CAPTURE_WIDTH as f32 / CAPTURE_HEIGHT as f32;
    (focus, (size.x / aspect).max(size.y) * 1.13 / VIEW_HEIGHT)
}

fn room_sequence(home: &Home, walk: &[StoreyPosition]) -> Vec<RoomKind> {
    let mut roles: Vec<_> = walk
        .iter()
        .filter_map(|at| {
            if at.level != 0 {
                return None;
            }
            match home.structure.floor(0)?.cell(at.point)? {
                FloorCellKind::Room(role) => Some(role),
                _ => None,
            }
        })
        .collect();
    roles.dedup();
    roles
}

fn finish(expedition: &Expedition, demo: &mut CompactDemo, kit: &str) -> Result<(), &'static str> {
    let world = &expedition.world;
    let visit = &demo.visit;
    let stair = visit.stairs.stair;
    let crossings: Vec<_> = demo
        .walk
        .windows(2)
        .filter_map(|step| {
            (step[0].level == step[1].level && step[0].point.chunk() != step[1].point.chunk())
                .then_some([step[0], step[1]])
        })
        .collect();
    let (saved, byte_count) = demo.saved.ok_or("missing upstairs save checkpoint")?;
    if position(world) != grade(visit.homes[2].site.access)
        || world.active_interior().is_some()
        || demo.first_checks.len() != visit.homes.len()
        || demo.rooms.len()
            != visit
                .homes
                .iter()
                .map(|home| home.rooms.len())
                .sum::<usize>()
                + 1
        || demo.stairs != [[stair.lower, stair.upper], [stair.upper, stair.lower]]
        || demo.views.len() != View::ALL.len()
        || crossings.is_empty()
        || !demo.walk.windows(5).any(|steps| {
            steps
                == [
                    visit.yard.inside.end,
                    visit.yard.door,
                    visit.yard.outside,
                    visit.yard.door,
                    visit.yard.inside.end,
                ]
        })
        || demo.doors.iter().any(|&door| !world.door_open_at(door))
    {
        return Err("the compact neighborhood walk did not finish its witnessed route");
    }
    let mut houses = Vec::new();
    for (index, home) in visit.homes.iter().enumerate() {
        let entry = [home.entrance.approach, home.entrance.door, home.first];
        let departure = [home.first, home.entrance.door, home.entrance.approach];
        let arrived = demo
            .walk
            .windows(3)
            .position(|step| step == entry)
            .ok_or("missing a real entry from the driveway")?;
        let left = demo
            .walk
            .windows(3)
            .rposition(|step| step == departure)
            .filter(|&left| left > arrived)
            .ok_or("missing a real departure to the driveway")?;
        let roles = room_sequence(home, &demo.walk[arrived..=left]);
        if index == 1
            && !roles
                .windows(3)
                .any(|path| path == [RoomKind::Living, RoomKind::Circulation, RoomKind::Bath])
        {
            return Err("the living-entry bathroom route did not use the side passage");
        }
        let inspected: Vec<_> = demo
            .rooms
            .iter()
            .filter(|(house, _)| *house == index)
            .map(|(_, room)| {
                json!({
                    "room": format!("{:?}", room.function), "position": room.position,
                    "fixture": format!("{:?}", room.fixture.role), "fixturePoint": room.fixture.point,
                    "fixtureStepBlocked": true,
                })
            })
            .collect();
        houses.push(json!({
            "family": format!("{:?}", home.family), "door": home.site.id,
            "access": home.site.access, "donor": home.site.donor, "cluster": home.site.cluster,
            "storeys": home.structure.above_ground_floors(), "fromFrontDoor": format!("{:?}", home.first_function),
            "gradeRoomSequence": roles.iter().map(|role| format!("{role:?}")).collect::<Vec<_>>(),
            "entered": entry, "departed": departure, "fixtureChecks": inspected,
        }));
    }
    let mut roads = Vec::new();
    for (index, path) in visit.road.iter().enumerate() {
        let leg: Vec<_> = std::iter::once(visit.homes[index].site.access)
            .chain(path.iter().copied())
            .map(grade)
            .collect();
        if !demo.walk.windows(leg.len()).any(|step| step == leg)
            || leg.last() != Some(&grade(visit.homes[index + 1].site.access))
        {
            return Err("the recorded walk omitted a sidewalk-free public road leg");
        }
        roads.push(leg);
    }
    let report = json!({
        "seed": world.seed(), "version": world.generation_version(), "kit": kit,
        "roadLink": visit.homes[0].site.road, "singleCluster": visit.homes.iter()
            .all(|home| home.site.cluster == visit.homes[0].site.cluster),
        "homes": houses, "doorsBlockedThenOpened": demo.doors,
        "stairTransitions": demo.stairs, "upperOpeningBlocked": true,
        "kitchenYard": {"room": visit.yard.inside.end, "door": visit.yard.door, "yard": visit.yard.outside,
            "closedBlockedAndReopenedFromYard": true, "restoredOpen": world.door_open_at(visit.yard.door)},
        "restored": {"position": saved, "saveBytes": byte_count, "roundTripByteIdentical": true},
        "actualWalk": demo.walk, "walkingSteps": demo.walk.len() - 1 - demo.stairs.len(),
        "chunkBoundarySteps": crossings, "roadLegs": roads,
        "roadMatchesGeneratorVersion": FRINGE_REGION_GENERATOR_VERSION, "returnedToRoad": position(world),
        "views": demo.views,
    });
    fs::write(
        expedition.capture_dir.join("compact-report.json"),
        report.to_string(),
    )
    .map_err(|_| "could not write compact-report.json")?;
    demo.waiting = true;
    demo.delay = 10.0;
    Ok(())
}
