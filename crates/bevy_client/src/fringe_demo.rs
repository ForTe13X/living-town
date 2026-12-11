//! Native evidence for a furnished house and its existing road beyond the settlement.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    time::SystemTime,
};

use bevy::prelude::*;
use serde_json::{Value, json};
use worldgen::{
    BuildingKind, ChunkCoord, Feature, Point, PropRole, PropSlot, RoomKind, Terrain,
    region::LandUse,
    regional::{
        CIVIC_REGION_GENERATOR_VERSION, FRINGE_REGION_GENERATOR_VERSION, FringeSite, FringeTile,
        RegionalWorld,
    },
    storeys::{BuildingStoreys, FloorCellKind, StairFlight, StoreyPosition, plan_building},
};

use super::{
    ActionResult, ActiveKit, Expedition, Sandbox, assembly_view, begin_stair, capture_frame,
    explorer_elevation, finished_demo_capture, ground, interact, manhattan, resident_zoom, restore,
    route_between, save_expedition,
};

const CAPTURES: [&str; 6] = [
    "01-fringe-house-and-road.png",
    "02-fringe-closed-entry.png",
    "03-fringe-ground-interior.png",
    "04-fringe-restored-upper-room.png",
    "05-fringe-neighbor.png",
    "06-fringe-road-into-open-country.png",
];

#[derive(Clone, Copy, Debug)]
enum Stage {
    Walk(StoreyPosition),
    Road(usize),
    CheckClosedDoor,
    OpenDoor,
    Stair(bool),
    CheckUpperDoor,
    OpenInteriorDoor(DoorApproach),
    CheckFixture(bool),
    SaveReload,
    Frame(usize),
    Capture(usize),
}

#[derive(Clone, Copy)]
struct Gap {
    road: Point,
    center: Point,
    terrain: Terrain,
    land_use: LandUse,
}

#[derive(Clone, Copy, Debug)]
struct DoorApproach {
    door: StoreyPosition,
    threshold: StoreyPosition,
}

struct UpperRoom {
    flight: StairFlight,
    lower_doors: Vec<DoorApproach>,
    target: StoreyPosition,
    fixture: PropSlot,
    door: Option<DoorApproach>,
}

struct Visit {
    site: FringeSite,
    neighbor: FringeSite,
    gap: Gap,
    road_legs: [VecDeque<Point>; 2],
    structure: BuildingStoreys,
    threshold: Point,
    inside: Point,
    usable: Point,
    use_kind: RoomKind,
    fixture: PropSlot,
    upper: UpperRoom,
    footprint_chunks: BTreeSet<ChunkCoord>,
    measured_tiles: BTreeMap<String, usize>,
    donor_terrain: Terrain,
    donor_dwelling_count: usize,
    donor_footprint: usize,
    cluster_houses: usize,
    first_lawn_m: i32,
}

impl Visit {
    fn house_route(&self, world: &Sandbox, target: StoreyPosition) -> Option<VecDeque<Point>> {
        if world.player_level() != target.level {
            return None;
        }
        route_between(world.player(), target.point, false, |point| {
            (target.level != 0
                || point == self.site.access
                || matches!(
                    self.site.tile(point),
                    Some(FringeTile::Drive | FringeTile::Door | FringeTile::Floor)
                ))
                && world.is_walkable(point)
        })
    }
}

#[derive(Resource)]
pub(super) struct FringeDemo {
    visit: Visit,
    stages: VecDeque<Stage>,
    started: SystemTime,
    delay: f32,
    expected: VecDeque<Point>,
    walk: Vec<StoreyPosition>,
    stair_transitions: Vec<[StoreyPosition; 2]>,
    closed_verified: bool,
    fixture_verified: bool,
    upper_closed_verified: bool,
    upper_fixture_verified: bool,
    saved: Option<StoreyPosition>,
    views: Vec<Value>,
    waiting: bool,
}

impl FringeDemo {
    pub(super) fn build(seed: u64) -> Option<(Sandbox, Self)> {
        let region = RegionalWorld::with_version(seed, FRINGE_REGION_GENERATOR_VERSION)?;
        let previous = RegionalWorld::with_version(seed, CIVIC_REGION_GENERATOR_VERSION)?;
        let visit = choose(&region, &previous)?;
        let world = Sandbox::from_region_at(region, visit.site.access)?;
        let stages = script(&visit);
        let start = world.player();
        Some((
            world,
            Self {
                visit,
                stages,
                started: SystemTime::now(),
                delay: 1.0,
                expected: VecDeque::new(),
                walk: vec![grade(start)],
                stair_transitions: Vec::new(),
                closed_verified: false,
                fixture_verified: false,
                upper_closed_verified: false,
                upper_fixture_verified: false,
                saved: None,
                views: Vec::new(),
                waiting: false,
            },
        ))
    }

    fn observe_walk(&mut self, world: &Sandbox) -> Result<(), &'static str> {
        let previous = *self.walk.last().expect("recorded home start");
        let next = position(world);
        if next.level != previous.level {
            return Err("the cardinal walk crossed storeys without a recorded stair transition");
        }
        if next != previous {
            if manhattan(previous.point, next.point) != 1
                || self.expected.pop_front() != Some(next.point)
            {
                return Err("movement diverged from the recorded cardinal route");
            }
            self.walk.push(next);
        }
        Ok(())
    }
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<FringeDemo>>,
    mut expedition: ResMut<Expedition>,
    kit: Res<ActiveKit>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else { return };
    if let Err(error) = demo.observe_walk(&expedition.world) {
        eprintln!("Fringe movement failed: {error}");
        exit.write(AppExit::error());
        return;
    }
    if !expedition.path.is_empty() || expedition.stair_motion.is_some() {
        return;
    }
    if !demo.expected.is_empty() {
        eprintln!("The fringe walk stopped before reaching its destination");
        exit.write(AppExit::error());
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
            eprintln!("The fringe captures did not finish");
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
        eprintln!("Fringe walk failed at {stage:?}: {error}");
        exit.write(AppExit::error());
    }
}

fn script(visit: &Visit) -> VecDeque<Stage> {
    use Stage::{
        Capture, CheckClosedDoor, CheckFixture, CheckUpperDoor, Frame, OpenDoor, OpenInteriorDoor,
        Road, SaveReload, Stair, Walk,
    };

    let midpoint = Point::new(
        (visit.site.access.x + visit.threshold.x) / 2,
        (visit.site.access.y + visit.threshold.y) / 2,
    );
    let mut stages = VecDeque::from([
        Walk(grade(midpoint)),
        Frame(0),
        Capture(0),
        Walk(grade(visit.threshold)),
        CheckClosedDoor,
        Frame(1),
        Capture(1),
        OpenDoor,
        Walk(grade(visit.inside)),
        Walk(grade(visit.usable)),
        CheckFixture(false),
        Frame(2),
        Capture(2),
    ]);
    for &door in &visit.upper.lower_doors {
        stages.extend([Walk(door.threshold), OpenInteriorDoor(door)]);
    }
    stages.extend([Walk(visit.upper.flight.lower), Stair(true)]);
    if let Some(bedroom) = visit.upper.door {
        stages.extend([
            Walk(bedroom.threshold),
            CheckUpperDoor,
            OpenInteriorDoor(bedroom),
        ]);
    }
    stages.extend([
        Walk(visit.upper.target),
        CheckFixture(true),
        SaveReload,
        Frame(3),
        Capture(3),
        Walk(visit.upper.flight.upper),
        Stair(false),
        Walk(grade(visit.inside)),
        Walk(grade(visit.threshold)),
        Walk(grade(visit.site.access)),
        Road(0),
        Frame(4),
        Capture(4),
        Road(1),
        Frame(5),
        Capture(5),
    ]);
    stages
}

fn take_stage(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut FringeDemo,
    stage: Stage,
) -> Result<(), &'static str> {
    let visit = &demo.visit;
    let player = expedition.world.player();
    demo.delay = match stage {
        Stage::Walk(target) => {
            let path = visit
                .house_route(&expedition.world, target)
                .ok_or("the house route was blocked")?;
            demo.expected.clone_from(&path);
            expedition.path = path;
            0.12
        }
        Stage::Road(index) => {
            let start = if index == 0 {
                visit.site.access
            } else {
                visit.neighbor.access
            };
            let path = &visit.road_legs[index];
            if player != start
                || expedition.world.active_interior().is_some()
                || !path.iter().all(|&point| {
                    matches!(
                        expedition.world.tile(point).terrain,
                        Terrain::Road | Terrain::Bridge
                    ) && expedition.world.is_walkable(point)
                })
            {
                return Err("the established road no longer connects the surveyed frontages");
            }
            demo.expected.clone_from(path);
            expedition.path.clone_from(path);
            0.12
        }
        Stage::CheckClosedDoor => {
            let world = &mut expedition.world;
            if player != visit.threshold
                || world.interaction_feature(visit.site.id) != Some(Feature::Door)
                || world.door_open(visit.site.id)
                || !blocked_step(world, visit.site.id)
            {
                return Err("the front door failed to block the closed entrance");
            }
            demo.closed_verified = true;
            0.20
        }
        Stage::OpenDoor => {
            if player != visit.threshold
                || interact(expedition, visit.site.id) != ActionResult::DoorOpened
                || !expedition.world.is_walkable(visit.site.id)
            {
                return Err("the front door failed ordinary interaction");
            }
            0.15
        }
        Stage::Stair(up) => {
            let flight = visit.upper.flight;
            let (from, to) = if up {
                (flight.lower, flight.upper)
            } else {
                (flight.upper, flight.lower)
            };
            if position(&expedition.world) != from
                || expedition.world.stair_destination(up) != Some(to)
                || !begin_stair(expedition, up)
                || position(&expedition.world) != to
                || expedition.world.active_interior() != Some(&visit.structure)
            {
                return Err("the moved staircase did not connect its two expected landings");
            }
            if up {
                let floor = visit
                    .structure
                    .floor(to.level)
                    .ok_or("missing upper floor")?;
                if !flight.treads.iter().all(|&point| {
                    floor.cell(point) == Some(FloorCellKind::Opening)
                        && !expedition.world.is_walkable(point)
                }) {
                    return Err("the moved upper shaft did not block ordinary walking");
                }
            }
            demo.stair_transitions.push([from, to]);
            demo.walk.push(to);
            0.20
        }
        Stage::CheckUpperDoor => {
            let bedroom = visit.upper.door.ok_or("missing selected bedroom door")?;
            let world = &mut expedition.world;
            if position(world) != bedroom.threshold
                || world.interaction_feature(bedroom.door.point) != Some(Feature::Door)
                || world.door_open_at(bedroom.door)
                || !blocked_step(world, bedroom.door.point)
                || visit.house_route(world, visit.upper.target).is_some()
            {
                return Err("the upper bedroom was accessible with its door shut");
            }
            demo.upper_closed_verified = true;
            0.20
        }
        Stage::OpenInteriorDoor(door) => {
            if position(&expedition.world) != door.threshold
                || interact(expedition, door.door.point) != ActionResult::DoorOpened
                || !expedition.world.door_open_at(door.door)
            {
                return Err("an interior door failed ordinary interaction");
            }
            0.15
        }
        Stage::CheckFixture(upstairs) => {
            let world = &mut expedition.world;
            let (target, fixture) = if upstairs {
                (visit.upper.target, visit.upper.fixture)
            } else {
                (grade(visit.usable), visit.fixture)
            };
            if position(world) != target
                || world.active_interior() != Some(&visit.structure)
                || !blocked_step(world, fixture.point)
            {
                return Err("the household fixture failed to block an ordinary step");
            }
            if upstairs {
                demo.upper_fixture_verified = true;
            } else {
                demo.fixture_verified = true;
            }
            0.20
        }
        Stage::SaveReload => {
            let state = expedition
                .world
                .to_json()
                .map_err(|_| "could not serialize the house")?;
            let saved = position(&expedition.world);
            if saved != visit.upper.target
                || !demo.upper_fixture_verified
                || !save_expedition(expedition)
                || !restore(commands, expedition)
                || expedition.world.to_json().ok().as_ref() != Some(&state)
                || position(&expedition.world) != saved
                || expedition.world.active_interior() != Some(&visit.structure)
                || !expedition.world.door_open(visit.site.id)
                || visit
                    .upper
                    .lower_doors
                    .iter()
                    .any(|door| !expedition.world.door_open_at(door.door))
                || visit
                    .upper
                    .door
                    .is_some_and(|bedroom| !expedition.world.door_open_at(bedroom.door))
                || expedition.world.is_walkable(visit.upper.fixture.point)
                || expedition.world.fringe_site_at(visit.site.id) != Some(visit.site)
                || expedition.world.fringe_site_at(visit.neighbor.id) != Some(visit.neighbor)
                || expedition.world.tile(visit.site.donor).terrain != visit.donor_terrain
            {
                return Err(
                    "the upstairs save did not restore the exact room, doors, fixtures and neighborhood",
                );
            }
            demo.saved = Some(saved);
            0.5
        }
        Stage::Frame(index) => {
            let house = ground(visit.site.id);
            let neighbor = ground(visit.neighbor.id);
            let (point, zoom, status) = match index {
                0 => (
                    ground(visit.site.access).lerp(house, 0.71),
                    2.15,
                    "The existing road serves a cluster of large home lots.",
                ),
                1 => (
                    house.lerp(ground(visit.site.access), 0.18),
                    1.57,
                    "The front door is closed. The driveway connects it to the road.",
                ),
                2 => (
                    ground(visit.usable).lerp(house, 0.17),
                    1.60,
                    "The open front door leads into a furnished ground floor.",
                ),
                3 => (
                    ground(visit.upper.target.point)
                        .lerp(ground(visit.upper.flight.upper.point), 0.26)
                        + Vec3::Y * explorer_elevation(&expedition.world),
                    1.25,
                    "The save restored the upstairs bedroom and open doors.",
                ),
                4 => (
                    neighbor.lerp(ground(visit.neighbor.access), 0.36),
                    2.37,
                    "The same road continues past the next occupied frontage.",
                ),
                _ => (
                    ground(visit.gap.road).lerp(ground(visit.gap.center), 0.50),
                    2.42,
                    "The road leaves the home lots and continues alongside open country.",
                ),
            };
            expedition.camera_focus = Some(point);
            expedition.zoom = resident_zoom(player, point, zoom);
            expedition.status = status.into();
            0.9
        }
        Stage::Capture(index) => {
            capture_frame(commands, expedition, CAPTURES[index]);
            demo.views.push(json!({
                "image": CAPTURES[index], "pose": player, "cameraScale": expedition.camera_scale,
                "level": expedition.world.player_level(),
                "heightM": explorer_elevation(&expedition.world),
                "cameraFocus": expedition.camera_focus.map(|focus| [focus.x, focus.y, focus.z]),
            }));
            0.28
        }
    };
    Ok(())
}

fn finish(expedition: &Expedition, demo: &mut FringeDemo, kit: &str) -> Result<(), &'static str> {
    let world = &expedition.world;
    let visit = &demo.visit;
    let entry = [visit.threshold, visit.site.id, visit.inside];
    let departure = [visit.inside, visit.site.id, visit.threshold];
    let mut walk: Vec<_> = demo
        .walk
        .iter()
        .filter_map(|position| (position.level == 0).then_some(position.point))
        .collect();
    // Both halves of the stair trip use the same landing at grade.
    walk.dedup();
    let crossings: Vec<_> = walk
        .windows(2)
        .filter(|step| step[0].chunk() != step[1].chunk())
        .map(|step| [step[0], step[1]])
        .collect();
    let road: Vec<_> = std::iter::once(visit.site.access)
        .chain(visit.road_legs.iter().flatten().copied())
        .collect();
    let upper = &visit.upper;
    let upper_steps = demo
        .walk
        .windows(2)
        .filter(|step| {
            step.iter()
                .all(|position| position.level == upper.target.level)
        })
        .count();
    if world.player() != visit.gap.road
        || world.player_level() != 0
        || world.active_interior().is_some()
        || !world.door_open(visit.site.id)
        || !demo.closed_verified
        || !demo.fixture_verified
        || !demo.upper_fixture_verified
        || upper
            .door
            .is_some_and(|bedroom| !demo.upper_closed_verified || !world.door_open_at(bedroom.door))
        || demo.saved != Some(upper.target)
        || demo.stair_transitions
            != [
                [upper.flight.lower, upper.flight.upper],
                [upper.flight.upper, upper.flight.lower],
            ]
        || upper_steps < 2
        || demo.views.len() != CAPTURES.len()
        || crossings.is_empty()
        || !walk.windows(3).any(|step| step == entry)
        || !walk.windows(3).any(|step| step == departure)
        || !walk.ends_with(&road)
        || !gap_patch(visit.gap.center).all(|point| {
            world.fringe_site_at(point).is_none() && country_terrain(world.tile(point).terrain)
        })
    {
        return Err(
            "the walk did not complete the route from the home to the open-country witness",
        );
    }
    let report = json!({
        "seed": world.seed(), "version": world.generation_version(), "kit": kit,
        "settlement": visit.site.settlement,
        "cluster": visit.site.cluster, "roadLink": visit.site.road,
        "housesInCluster": visit.cluster_houses,
        "home": {"door": visit.site.id, "curb": visit.site.access, "min": visit.site.min,
            "maxExclusive": visit.site.max, "forward": visit.site.forward, "siteTiles": visit.measured_tiles,
            "checkedChunks": visit.footprint_chunks, "firstManagedLawnFromCurbM": visit.first_lawn_m,
            "mailbox": visit.site.mailbox, "mailboxDistanceFromCurbM": manhattan(visit.site.access, visit.site.mailbox)},
        "vacatedLot": {"door": visit.site.donor, "baselineGenerator": CIVIC_REGION_GENERATOR_VERSION,
            "oldDwellings": visit.donor_dwelling_count, "replacementDwellings": visit.donor_dwelling_count,
            "retiredFootprintTiles": visit.donor_footprint,
            "projectedTerrain": format!("{:?}", visit.donor_terrain), "oldBuildingAbsent": true},
        "secondHome": {"door": visit.neighbor.id, "curb": visit.neighbor.access,
            "min": visit.neighbor.min, "maxExclusive": visit.neighbor.max},
        "openCountry": {"road": visit.gap.road, "sampleCenter": visit.gap.center, "sampleTiles": 81,
            "terrainAtCenter": format!("{:?}", visit.gap.terrain), "atlasLandUse": format!("{:?}", visit.gap.land_use),
            "unchangedFromBaseline": true, "roadExitsWithin17M": 2},
        "enteredAt": entry, "departedAt": departure, "frontDoorClosedStepBlocked": true,
        "interiorUse": {"room": format!("{:?}", visit.use_kind), "position": visit.usable,
            "fixture": format!("{:?}", visit.fixture.role), "fixturePoint": visit.fixture.point,
            "fixtureStepBlocked": true},
        "upperRoom": {"room": "Rest", "position": upper.target,
            "heightM": assembly_view::storey_elevation(BuildingKind::House, upper.target.level),
            "fixture": format!("{:?}", upper.fixture.role), "fixturePoint": upper.fixture.point,
            "fixtureStepBlocked": true, "building": visit.structure.id,
            "bedroomDoor": upper.door.map(|bedroom| bedroom.door),
            "bedroomDoorClosedStepBlocked": demo.upper_closed_verified,
            "bedroomDoorRestoredOpen": upper.door.map(|bedroom| world.door_open_at(bedroom.door)),
            "stairShaftBlocked": true, "steps": upper_steps},
        "stairTransitions": demo.stair_transitions,
        "groundInteriorDoorsRestoredOpen": upper.lower_doors.iter().map(|door| door.door).collect::<Vec<_>>(),
        "savedAndRestored": demo.saved, "saveBytesRoundTrip": true,
        "actualWalk": walk, "steps": walk.len() - 1, "chunkBoundarySteps": crossings,
        "actualStoreyWalk": demo.walk,
        "existingRoadWalk": road, "existingRoadSteps": road.len() - 1,
        "existingRoadMatchesBaseline": true, "views": demo.views,
    });
    fs::write(
        expedition.capture_dir.join("fringe-report.json"),
        report.to_string(),
    )
    .map_err(|_| "could not write fringe-report.json")?;
    demo.waiting = true;
    demo.delay = 10.0;
    Ok(())
}

fn blocked_step(world: &mut Sandbox, target: Point) -> bool {
    let start = world.player();
    manhattan(start, target) == 1
        && !world.is_walkable(target)
        && !world.step(target.x - start.x, target.y - start.y)
        && world.player() == start
}

fn adjacent(point: Point) -> impl Iterator<Item = Point> {
    [(1, 0), (0, 1), (-1, 0), (0, -1)]
        .into_iter()
        .map(move |(dx, dy)| Point::new(point.x + dx, point.y + dy))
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

fn choose(world: &RegionalWorld, before: &RegionalWorld) -> Option<Visit> {
    let mut by_cluster = BTreeMap::<_, Vec<FringeSite>>::new();
    for &site in world.fringe_sites() {
        by_cluster
            .entry((site.settlement, site.cluster, site.road))
            .or_default()
            .push(site);
    }
    let mut groups: Vec<_> = by_cluster
        .into_values()
        .filter(|group| group.len() >= 2)
        .collect();
    groups.sort_unstable_by_key(|group| {
        let nearest = group
            .iter()
            .map(|site| manhattan(world.spawn(), site.access))
            .min()
            .unwrap_or(0);
        let visible = group
            .iter()
            .any(|site| site.forward.iter().sum::<i32>() < 0);
        (!visible, nearest, group[0].cluster)
    });
    let mut fallback = None;
    for visit in groups
        .into_iter()
        .take(32)
        .filter_map(|group| follow_cluster(world, before, &group))
    {
        if visit.gap.terrain == Terrain::Field {
            return Some(visit);
        }
        fallback.get_or_insert(visit);
    }
    fallback
}

fn follow_cluster(
    world: &RegionalWorld,
    before: &RegionalWorld,
    group: &[FringeSite],
) -> Option<Visit> {
    let anchor = group[0];
    let [mut from, mut to] = anchor.road;
    if to == anchor.settlement {
        std::mem::swap(&mut from, &mut to);
    }
    let road = world.road_link_route(from, to)?;
    if before.road_link_route(from, to).as_deref() != Some(road.as_slice()) {
        return None;
    }
    let mut attached: Vec<_> = group
        .iter()
        .filter_map(|site| {
            let (index, &point) = road
                .iter()
                .enumerate()
                .min_by_key(|(_, p)| manhattan(site.access, **p))?;
            (manhattan(site.access, point) <= 16).then_some((index, *site))
        })
        .collect();
    attached.sort_unstable_by_key(|&(index, site)| (index, site.id));
    let (neighbor_index, neighbor) = attached.pop()?;
    let (gap_index, gap) = open_country(world, before, &road, neighbor_index, neighbor.forward)?;
    let travel_to_gap = road_leg(
        world,
        before,
        &road,
        (neighbor.access, neighbor_index),
        (gap.road, gap_index),
    )?;
    attached.into_iter().rev().find_map(|(index, site)| {
        let travel_to_neighbor = road_leg(
            world,
            before,
            &road,
            (site.access, index),
            (neighbor.access, neighbor_index),
        )?;
        select(
            world,
            before,
            site,
            neighbor,
            gap,
            [travel_to_neighbor, travel_to_gap.clone()],
        )
    })
}

fn unchanged_road(world: &RegionalWorld, before: &RegionalWorld, point: Point) -> bool {
    let tile = world.tile(point);
    matches!(tile.terrain, Terrain::Road | Terrain::Bridge)
        && tile.walkable()
        && before.tile(point) == tile
}

fn road_leg(
    world: &RegionalWorld,
    before: &RegionalWorld,
    road: &[Point],
    (from, first): (Point, usize),
    (to, last): (Point, usize),
) -> Option<VecDeque<Point>> {
    if last < first || last - first > 320 || from == to {
        return None;
    }
    let road_tile = |point| unchanged_road(world, before, point);
    if !road_tile(from) || !road_tile(to) {
        return None;
    }
    let mut path = route_between(from, road[first], false, road_tile)?;
    path.extend((first + 1..=last).map(|index| road[index]));
    path.extend(route_between(road[last], to, false, road_tile)?);
    let valid = path.iter().all(|&point| road_tile(point))
        && std::iter::once(from)
            .chain(path.iter().copied())
            .zip(path.iter().copied())
            .all(|(a, b)| manhattan(a, b) == 1);
    valid.then_some(path)
}

fn gap_patch(center: Point) -> impl Iterator<Item = Point> {
    (-4..=4).flat_map(move |dx| (-4..=4).map(move |dy| Point::new(center.x + dx, center.y + dy)))
}

fn country_terrain(terrain: Terrain) -> bool {
    matches!(terrain, Terrain::Field | Terrain::Grass | Terrain::Forest)
}

fn through_road(world: &RegionalWorld, center: Point) -> bool {
    // An ordinary through road crosses the perimeter in two continuous runs.
    let radius = 17;
    let range = -radius..radius;
    let ring: Vec<_> = range
        .clone()
        .map(|step| (step, -radius))
        .chain(range.clone().map(|step| (radius, step)))
        .chain(range.clone().map(|step| (-step, radius)))
        .chain(range.map(|step| (-radius, -step)))
        .map(|(dx, dy)| {
            matches!(
                world.tile(Point::new(center.x + dx, center.y + dy)).terrain,
                Terrain::Road | Terrain::Bridge
            )
        })
        .collect();
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .filter(|&(&a, &b)| !a && b)
        .count()
        == 2
}

fn open_country(
    world: &RegionalWorld,
    before: &RegionalWorld,
    road: &[Point],
    last_site: usize,
    [forward_x, forward_y]: [i32; 2],
) -> Option<(usize, Gap)> {
    let is_country = |point| {
        let tile = world.tile(point);
        country_terrain(tile.terrain)
            && tile.feature.is_none()
            && world.fringe_site_at(point).is_none()
            && tile == before.tile(point)
            && world.atlas().sample(point).is_some_and(|sample| {
                sample.settlement.is_none()
                    && matches!(
                        sample.land_use,
                        LandUse::Cropland | LandUse::Pasture | LandUse::Woodland
                    )
            })
    };
    let mut fallback = None;
    for index in (last_site + 28..road.len().min(last_site + 146)).step_by(3) {
        let anchor = road[index];
        if !unchanged_road(world, before, anchor) || !through_road(world, anchor) {
            continue;
        }
        for distance in [17, 24, -17, -24] {
            let center = Point::new(
                anchor.x + forward_x * distance,
                anchor.y + forward_y * distance,
            );
            if gap_patch(center).all(is_country) {
                let terrain = world.tile(center).terrain;
                let land_use = world.atlas().sample(center)?.land_use;
                let candidate = (
                    index,
                    Gap {
                        road: anchor,
                        center,
                        terrain,
                        land_use,
                    },
                );
                if terrain == Terrain::Field {
                    return Some(candidate);
                }
                fallback.get_or_insert(candidate);
            }
        }
    }
    fallback
}

fn select_upper(structure: &BuildingStoreys, entrance: StoreyPosition) -> Option<UpperRoom> {
    let flight = structure
        .stairs
        .iter()
        .copied()
        .find(|stairs| stairs.lower.level == 0 && stairs.upper.level == 1)?;
    let lower = structure.floor(flight.lower.level)?;
    let path = route_between(entrance.point, flight.lower.point, false, |point| {
        lower.cell(point).is_some_and(FloorCellKind::walkable)
            && !lower.props.iter().any(|prop| prop.point == point)
    })?;
    let lower_doors = std::iter::once(entrance.point)
        .chain(path.iter().copied())
        .zip(path.iter().copied())
        .filter_map(|(threshold, door)| {
            (lower.cell(door) == Some(FloorCellKind::Door)).then_some(DoorApproach {
                threshold: grade(threshold),
                door: grade(door),
            })
        })
        .collect();
    let floor = structure.floor(flight.upper.level)?;
    let upper = |point| StoreyPosition {
        point,
        level: floor.level,
    };
    let rest = FloorCellKind::Room(RoomKind::Rest);
    let targets: Vec<_> = floor
        .props
        .iter()
        .filter(|prop| floor.cell(prop.point) == Some(rest))
        .flat_map(|&fixture| {
            adjacent(fixture.point)
                .filter(|&point| {
                    floor.cell(point) == Some(rest) && manhattan(point, flight.upper.point) >= 2
                })
                .map(move |point| (upper(point), fixture))
        })
        .collect();
    let common = structure.reachable_cells(flight.upper, |at| at == entrance);
    for entry in floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Door)
    {
        let door = upper(entry.point);
        let Some(threshold) = adjacent(entry.point)
            .map(upper)
            .find(|point| common.contains(point))
        else {
            continue;
        };
        let opened = structure.reachable_cells(flight.upper, |at| at == entrance || at == door);
        if let Some(&(target, fixture)) = targets
            .iter()
            .find(|(target, _)| !common.contains(target) && opened.contains(target))
        {
            return Some(UpperRoom {
                flight,
                lower_doors,
                target,
                fixture,
                door: Some(DoorApproach { door, threshold }),
            });
        }
    }
    let &(target, fixture) = targets.iter().find(|(target, _)| common.contains(target))?;
    Some(UpperRoom {
        flight,
        lower_doors,
        target,
        fixture,
        door: None,
    })
}

fn select(
    world: &RegionalWorld,
    before: &RegionalWorld,
    site: FringeSite,
    neighbor: FringeSite,
    gap: Gap,
    road_legs: [VecDeque<Point>; 2],
) -> Option<Visit> {
    let plan = site.plan();
    let donor = before
        .buildings_in_chunk(site.donor.chunk())
        .into_iter()
        .find(|plan| plan.id == site.donor)?;
    let donor_terrain = world.tile(site.donor).terrain;
    if plan.kind != BuildingKind::House
        || donor.kind != BuildingKind::House
        || plan.dwellings.len() != 1
        || donor.dwellings.len() != 1
        || neighbor.plan().dwellings.len() != 1
        || donor_terrain != Terrain::Grass
        || donor.tiles.iter().any(|&point| {
            world.fringe_donor_at(point) != Some(site.donor)
                || world.building_id_at(point).is_some()
        })
    {
        return None;
    }
    let structure = plan_building(&plan);
    let floor = structure.floor(0)?;
    let [dx, dy] = site.forward;
    let threshold = Point::new(site.id.x - dx, site.id.y - dy);
    let driveway = |point| {
        (point == site.access || site.tile(point) == Some(FringeTile::Drive))
            && world.tile(point).walkable()
    };
    if !driveway(threshold)
        || floor.cell(site.id) != Some(FloorCellKind::Door)
        || world.tile(site.id).feature != Some(Feature::Door)
    {
        return None;
    }
    route_between(site.access, threshold, false, driveway)?;
    let reachable = structure.reachable_cells(grade(site.id), |at| at.point == site.id);
    let upper = select_upper(&structure, grade(site.id))?;
    let inside = adjacent(site.id).find(|&point| reachable.contains(&grade(point)))?;
    let (usable, use_kind, fixture) = floor
        .props
        .iter()
        .copied()
        .filter_map(|prop| {
            let FloorCellKind::Room(
                room @ (RoomKind::Living | RoomKind::Kitchen | RoomKind::Rest | RoomKind::Workshop),
            ) = floor.cell(prop.point)?
            else {
                return None;
            };
            let probe = adjacent(prop.point).find(|&point| {
                floor.cell(point) == Some(FloorCellKind::Room(room))
                    && reachable.contains(&grade(point))
            })?;
            Some((probe, room, prop))
        })
        .min_by_key(|&(probe, room, prop)| {
            (
                room != RoomKind::Living,
                prop.role != PropRole::Table,
                manhattan(probe, site.id),
                probe,
                prop.point,
            )
        })?;
    let mut measured_tiles = BTreeMap::new();
    let mut by_chunk = BTreeMap::<_, Vec<_>>::new();
    let mut first_lawn_m = i32::MAX;
    for (point, role) in site.tiles() {
        if role == FringeTile::Lawn {
            first_lawn_m =
                first_lawn_m.min((point.x - site.access.x) * dx + (point.y - site.access.y) * dy);
        }
        *measured_tiles.entry(format!("{role:?}")).or_default() += 1;
        by_chunk.entry(point.chunk()).or_default().push(point);
    }
    for (&coord, points) in &by_chunk {
        if !world.fringe_sites_in_chunk(coord).contains(&site) {
            return None;
        }
        let streamed = world.chunk(coord);
        if points.iter().any(|&point| {
            world.fringe_site_at(point) != Some(site)
                || streamed.tile(point) != Some(world.tile(point))
        }) {
            return None;
        }
        if plan.tiles.iter().any(|point| point.chunk() == coord)
            && !world.buildings_in_chunk(coord).contains(&plan)
        {
            return None;
        }
    }
    Some(Visit {
        site,
        neighbor,
        gap,
        road_legs,
        structure,
        threshold,
        inside,
        usable,
        use_kind,
        fixture,
        upper,
        footprint_chunks: by_chunk.into_keys().collect(),
        measured_tiles,
        donor_terrain,
        donor_dwelling_count: donor.dwellings.len(),
        donor_footprint: donor.tiles.len(),
        first_lawn_m,
        cluster_houses: world
            .fringe_sites()
            .iter()
            .filter(|other| {
                (other.settlement, other.cluster, other.road)
                    == (site.settlement, site.cluster, site.road)
            })
            .count(),
    })
}
