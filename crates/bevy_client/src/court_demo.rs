use bevy::prelude::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    time::SystemTime,
};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, CourtKind, CourtTile, Point, PublicCourt, Terrain,
    region::{LandUse, SettlementKind},
    regional::RegionalWorld,
    storeys::StoreyPosition,
};

use super::{
    Expedition, Sandbox, capture_frame, finished_demo_capture, ground, manhattan, restore,
    route_between, save_expedition, set_route,
};

const CAPTURES: [&str; 4] = [
    "01-court-street-context.png",
    "02-court-entry.png",
    "03-court-commons.png",
    "04-court-exit.png",
];
const ADJACENT: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

#[derive(Clone, Copy, Debug)]
enum Stage {
    Walk(Point, bool),
    InspectObstacle,
    SaveReload,
    Frame(usize),
    Capture(usize),
}

struct Witness {
    id: Point,
    door: Point,
    kind: BuildingKind,
    storeys: u8,
    storefront: Option<Point>,
}

struct Visit {
    court: PublicCourt,
    sidewalks: [Point; 2],
    commons: Point,
    obstacle: Point,
    obstacle_kind: CourtTile,
    checked_chunks: BTreeSet<ChunkCoord>,
    tile_counts: BTreeMap<String, usize>,
    settlement: u32,
    witnesses: Vec<Witness>,
}

#[derive(Resource)]
pub(super) struct CourtDemo {
    visit: Visit,
    stages: VecDeque<Stage>,
    started: SystemTime,
    delay: f32,
    previous: Point,
    expected: VecDeque<Point>,
    walk: Vec<Point>,
    seams: Vec<(Point, Point)>,
    views: Vec<Value>,
    obstacle_blocked: bool,
    restored: bool,
    waiting: bool,
}

impl CourtDemo {
    pub(super) fn build(seed: u64, kind: CourtKind) -> Option<(Sandbox, Self)> {
        let mut selected = None;
        let world = Sandbox::new_region_at(seed, |region| {
            let visit = choose(region, kind)?;
            let start = visit.sidewalks[0];
            selected = Some(visit);
            Some(start)
        })?;
        let visit = selected?;
        let previous = visit.sidewalks[0];
        let stages = script(&visit);
        Some((
            world,
            Self {
                visit,
                stages,
                started: SystemTime::now(),
                delay: 0.7,
                previous,
                expected: VecDeque::new(),
                walk: vec![previous],
                seams: Vec::new(),
                views: Vec::new(),
                obstacle_blocked: false,
                restored: false,
                waiting: false,
            },
        ))
    }

    fn observe_movement(&mut self, world: &Sandbox) -> Result<(), &'static str> {
        let next = world.player();
        if next == self.previous {
            return Ok(());
        }
        if world.player_level() != 0
            || manhattan(self.previous, next) != 1
            || self.expected.pop_front() != Some(next)
        {
            return Err("the walk did not follow its scheduled cardinal tiles");
        }
        let court = self.visit.court;
        if self.previous.chunk() != next.chunk()
            && court.tile(self.previous).is_some()
            && court.tile(next).is_some()
        {
            self.seams.push((self.previous, next));
        }
        self.walk.push(next);
        self.previous = next;
        Ok(())
    }
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<CourtDemo>>,
    mut expedition: ResMut<Expedition>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else { return };
    if let Err(error) = demo.observe_movement(&expedition.world) {
        eprintln!("Court movement verification failed: {error}");
        exit.write(AppExit::error());
        return;
    }
    if !expedition.path.is_empty() {
        return;
    }
    if !demo.expected.is_empty() {
        eprintln!("The court route stopped short of its next destination");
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
            eprintln!("The court captures did not finish");
            exit.write(AppExit::error());
        }
        return;
    }
    if demo.delay > 0.0 {
        return;
    }
    let stage = demo.stages.pop_front();
    let result = match stage {
        Some(stage) => take_stage(&mut commands, &mut expedition, &mut demo, stage),
        None => finish(&expedition, &mut demo),
    };
    if let Err(error) = result {
        eprintln!("Court visit failed at {stage:?}: {error}");
        exit.write(AppExit::error());
    }
}

fn take_stage(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut CourtDemo,
    stage: Stage,
) -> Result<(), &'static str> {
    let visit = &demo.visit;
    let player = expedition.world.player();
    demo.delay = match stage {
        Stage::Walk(point, inside) => {
            if inside {
                expedition.path = court_route(visit.court, player, point, |tile| {
                    expedition.world.is_walkable(tile)
                })
                .ok_or("the streamed court path is blocked")?;
            } else if !set_route(expedition, point, false) {
                return Err("the ordinary sidewalk route is blocked");
            }
            if expedition.path.back() != Some(&point) {
                return Err("the route missed its destination");
            }
            demo.expected.clone_from(&expedition.path);
            0.12
        }
        Stage::InspectObstacle => {
            let court = visit.court;
            let obstacle = visit.obstacle;
            if player != visit.commons
                || !visit.obstacle_kind.solid()
                || manhattan(player, obstacle) != 1
                || !expedition
                    .world
                    .courts_in_chunk(obstacle.chunk())
                    .iter()
                    .any(|candidate| {
                        *candidate == court && candidate.tile(obstacle) == Some(visit.obstacle_kind)
                    })
                || expedition.world.is_walkable(obstacle)
                || expedition
                    .world
                    .step(obstacle.x - player.x, obstacle.y - player.y)
                || expedition.world.player() != player
            {
                return Err("the selected planter, stall or bench did not block a cardinal move");
            }
            demo.obstacle_blocked = true;
            0.16
        }
        Stage::SaveReload => {
            let state = expedition
                .world
                .to_json()
                .map_err(|_| "could not serialize the court position")?;
            if player != visit.commons
                || expedition.world.active_interior().is_some()
                || !save_expedition(expedition)
                || !restore(commands, expedition)
                || expedition.world.player() != visit.commons
                || expedition.world.player_level() != 0
                || expedition.world.active_interior().is_some()
                || expedition.world.to_json().ok().as_ref() != Some(&state)
                || !expedition.world.is_walkable(visit.commons)
                || expedition.world.is_walkable(visit.obstacle)
                || !visit.checked_chunks.iter().all(|&coord| {
                    expedition
                        .world
                        .courts_in_chunk(coord)
                        .contains(&visit.court)
                })
                || !visit.witnesses.iter().all(|witness| {
                    expedition
                        .world
                        .buildings_in_chunk(witness.door.chunk())
                        .iter()
                        .any(|plan| {
                            plan.id == witness.id
                                && plan.kind == witness.kind
                                && plan.storeys == witness.storeys
                                && storefront_entrance(plan) == witness.storefront
                        })
                })
            {
                return Err(
                    "reloading did not restore the court, approach context, or solid fixture",
                );
            }
            demo.restored = true;
            0.35
        }
        Stage::Frame(index) => {
            let (zoom, status) = match index {
                0 => (
                    1.95,
                    "The west sidewalk connects the courtyard to the surrounding street block.",
                ),
                1 => (1.27, "Entering the court along its public passage."),
                2 => (
                    1.70,
                    "The commons, its solid fixtures and the saved position survived reload.",
                ),
                _ => (1.28, "Crossed the courtyard and reached the east sidewalk."),
            };
            expedition.camera_focus = Some(ground(player));
            expedition.zoom = zoom;
            expedition.status = status.into();
            0.85
        }
        Stage::Capture(index) => {
            capture_frame(commands, expedition, CAPTURES[index]);
            demo.views.push(json!({"image": CAPTURES[index], "position": grade(player), "cameraScale": expedition.camera_scale}));
            0.28
        }
    };
    Ok(())
}

fn script(visit: &Visit) -> VecDeque<Stage> {
    use Stage::{Capture, Frame, InspectObstacle, SaveReload, Walk};
    let [west, east] = visit.court.entrances;
    VecDeque::from([
        Frame(0),
        Capture(0),
        Walk(west, false),
        Frame(1),
        Capture(1),
        Walk(visit.commons, true),
        InspectObstacle,
        SaveReload,
        Frame(2),
        Capture(2),
        Walk(east, true),
        Walk(visit.sidewalks[1], false),
        Frame(3),
        Capture(3),
    ])
}

fn finish(expedition: &Expedition, demo: &mut CourtDemo) -> Result<(), &'static str> {
    let world = &expedition.world;
    let visit = &demo.visit;
    let [west, east] = visit.court.entrances;
    let entry = demo
        .walk
        .iter()
        .position(|&point| point == west)
        .ok_or("west entrance was not crossed")?;
    let exit = demo
        .walk
        .iter()
        .rposition(|&point| point == east)
        .ok_or("east entrance was not crossed")?;
    if world.player() != visit.sidewalks[1]
        || world.player_level() != 0
        || world.tile(visit.sidewalks[0]).terrain != Terrain::Pavement
        || world.tile(visit.sidewalks[1]).terrain != Terrain::Pavement
        || !demo.obstacle_blocked
        || !demo.restored
        || demo.seams.is_empty()
        || demo.views.len() != CAPTURES.len()
        || entry >= exit
        || !demo.walk[entry..=exit].contains(&visit.commons)
        || demo.walk[entry..=exit]
            .iter()
            .any(|&point| !passage(visit.court, point))
    {
        return Err("the court did not connect both sidewalks through the saved commons");
    }
    let court = visit.court;
    let report = json!({
        "seed": world.seed(),
        "version": world.generation_version(),
        "court": court.id,
        "kind": format!("{:?}", court.kind),
        "settlement": visit.settlement,
        "bounds": {"min": court.min, "max": court.max},
        "tileCounts": visit.tile_counts,
        "westSidewalk": grade(visit.sidewalks[0]),
        "eastSidewalk": grade(visit.sidewalks[1]),
        "westEntrance": grade(west),
        "eastEntrance": grade(east),
        "savedAndRestoredPosition": grade(visit.commons),
        "saveBytesRoundTrip": demo.restored,
        "blockedObstacle": {"tile": grade(visit.obstacle), "kind": format!("{:?}", visit.obstacle_kind), "cardinalStepBlocked": demo.obstacle_blocked},
        "verifiedCourtChunks": visit.checked_chunks,
        "steps": demo.walk.len() - 1,
        "courtSteps": exit - entry,
        "courtSeamCrossings": demo.seams.iter().map(|&(from, to)| json!({"from": grade(from), "to": grade(to)})).collect::<Vec<_>>(),
        "walk": demo.walk.iter().copied().map(grade).collect::<Vec<_>>(),
        "retainedNearbyBuildings": visit.witnesses.iter().map(|witness| json!({
            "building": witness.id, "door": witness.door, "kind": format!("{:?}", witness.kind),
            "storeys": witness.storeys, "storefront": witness.storefront,
        })).collect::<Vec<_>>(),
        "views": demo.views,
    });
    fs::write(
        expedition.capture_dir.join("court-survey.json"),
        report.to_string(),
    )
    .map_err(|_| "could not write court-survey.json")?;
    demo.waiting = true;
    demo.delay = 10.0;
    Ok(())
}

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn choose(world: &RegionalWorld, kind: CourtKind) -> Option<Visit> {
    let origin = world.spawn();
    let center = origin.chunk();
    let mut sampled = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for radius in [5, 11, 20, 34] {
        let mut courts: Vec<_> = (center.y - radius..=center.y + radius)
            .flat_map(|y| {
                (center.x - radius..=center.x + radius).map(move |x| ChunkCoord::new(x, y))
            })
            .filter(|&coord| sampled.insert(coord))
            .flat_map(|coord| world.courts_in_chunk(coord))
            .filter(|court| court.kind == kind && seen.insert(court.id))
            .collect();
        courts.sort_unstable_by_key(|court| (manhattan(origin, court_center(*court)), court.id));
        if let Some(visit) = courts.into_iter().find_map(|court| select(world, court)) {
            return Some(visit);
        }
    }
    None
}

fn select(world: &RegionalWorld, court: PublicCourt) -> Option<Visit> {
    let [west, east] = court.entrances;
    let center = court_center(court);
    let sample = world.atlas().sample(center)?;
    let settlement = sample.settlement?;
    if sample.water
        || sample.land_use != LandUse::Urban
        || settlement.kind != SettlementKind::Metro
        || west.x >= east.x
        || [west, east]
            .into_iter()
            .any(|point| court.tile(point) != Some(CourtTile::Walk))
    {
        return None;
    }
    let sidewalks = [sidewalk(world, court, west)?, sidewalk(world, court, east)?];
    let (checked_chunks, tile_counts) = verify_chunks(world, court)?;
    let traversable = |point| world.tile(point).walkable();
    let mut probes = Vec::new();
    for (obstacle, kind) in court.tiles().filter(|(_, tile)| tile.solid()) {
        for (dx, dy) in ADJACENT {
            let beside = Point::new(obstacle.x + dx, obstacle.y + dy);
            if passage(court, beside) {
                let visual = !matches!(kind, CourtTile::Stall | CourtTile::Planter);
                probes.push(((visual, manhattan(center, beside), beside, obstacle), kind));
            }
        }
    }
    probes.sort_unstable_by_key(|(rank, _)| *rank);
    let (commons, obstacle, obstacle_kind) =
        probes
            .into_iter()
            .find_map(|((_, _, beside, obstacle), kind)| {
                let west_path = court_route(court, west, beside, traversable)?;
                let east_path = court_route(court, beside, east, traversable)?;
                crosses_chunks(west, west_path.into_iter().chain(east_path))
                    .then_some((beside, obstacle, kind))
            })?;
    let witnesses = nearby_buildings(world, court, commons)?;
    Some(Visit {
        court,
        sidewalks,
        commons,
        obstacle,
        obstacle_kind,
        checked_chunks,
        tile_counts,
        settlement: settlement.id,
        witnesses,
    })
}

fn court_center(court: PublicCourt) -> Point {
    Point::new(
        court.min.x.midpoint(court.max.x),
        court.min.y.midpoint(court.max.y),
    )
}

fn sidewalk(world: &RegionalWorld, court: PublicCourt, entrance: Point) -> Option<Point> {
    [2, -2, 1, -1, 3, -3, 4, -4].into_iter().find_map(|dy| {
        let point = Point::new(entrance.x, entrance.y + dy);
        (court.tile(point).is_none()
            && world.tile(point).terrain == Terrain::Pavement
            && (entrance.y.min(point.y)..=entrance.y.max(point.y))
                .all(|y| world.tile(Point::new(entrance.x, y)).walkable()))
        .then_some(point)
    })
}

fn passage(court: PublicCourt, point: Point) -> bool {
    court.tile(point).is_some_and(|tile| !tile.solid())
}

fn court_route(
    court: PublicCourt,
    from: Point,
    to: Point,
    walkable: impl Fn(Point) -> bool,
) -> Option<VecDeque<Point>> {
    (passage(court, from) && walkable(from)).then_some(())?;
    route_between(from, to, false, |point| {
        passage(court, point) && walkable(point)
    })
}

fn crosses_chunks(from: Point, path: impl IntoIterator<Item = Point>) -> bool {
    path.into_iter().any(|point| point.chunk() != from.chunk())
}

fn verify_chunks(
    world: &RegionalWorld,
    court: PublicCourt,
) -> Option<(BTreeSet<ChunkCoord>, BTreeMap<String, usize>)> {
    let mut by_chunk: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let mut tile_counts = BTreeMap::new();
    for (point, tile) in court.tiles() {
        by_chunk
            .entry(point.chunk())
            .or_default()
            .push((point, tile));
        *tile_counts.entry(format!("{tile:?}")).or_default() += 1;
    }
    if by_chunk.len() < 2 {
        return None;
    }
    for (&coord, points) in &by_chunk {
        let streamed = world.chunk(coord);
        let court_view = world
            .courts_in_chunk(coord)
            .into_iter()
            .find(|&candidate| candidate == court)?;
        for &(point, tile) in points {
            let direct = world.tile(point);
            if court_view.tile(point) != Some(tile)
                || streamed.tile(point) != Some(direct)
                || direct.walkable() == tile.solid()
                || direct.terrain == Terrain::Floor
            {
                return None;
            }
        }
    }
    Some((by_chunk.into_keys().collect(), tile_counts))
}

fn nearby_buildings(
    world: &RegionalWorld,
    court: PublicCourt,
    commons: Point,
) -> Option<Vec<Witness>> {
    let min = Point::new(court.min.x - 8, court.min.y - 8).chunk();
    let max = Point::new(court.max.x + 8, court.max.y + 8).chunk();
    let mut seen = BTreeSet::new();
    let mut plans: Vec<BuildingPlan> = (min.y..=max.y)
        .flat_map(|y| (min.x..=max.x).map(move |x| ChunkCoord::new(x, y)))
        .flat_map(|coord| world.buildings_in_chunk(coord))
        .filter(|plan| seen.insert(plan.id))
        .collect();
    if plans
        .iter()
        .any(|plan| plan.tiles.iter().any(|&point| court.tile(point).is_some()))
    {
        return None;
    }
    plans.sort_unstable_by_key(|plan| {
        (
            court.kind == CourtKind::Market && storefront_entrance(plan).is_none(),
            manhattan(commons, plan.door),
            plan.id,
        )
    });
    let witnesses: Vec<_> = plans
        .into_iter()
        .take(6)
        .map(|plan| Witness {
            id: plan.id,
            door: plan.door,
            kind: plan.kind,
            storeys: plan.storeys,
            storefront: storefront_entrance(&plan),
        })
        .collect();
    (!witnesses.is_empty()).then_some(witnesses)
}

fn storefront_entrance(plan: &BuildingPlan) -> Option<Point> {
    plan.storefront
        .as_ref()
        .map(|store| store.entrance)
        .or_else(|| (plan.kind == BuildingKind::Shop).then_some(plan.door))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn court_crossing_counts_signed_chunk_boundaries() {
        let at = |x| Point::new(x, -37);
        assert!(!crosses_chunks(at(-3), [at(-2), at(-1)]));
        assert!(crosses_chunks(at(-3), [at(-2), at(-1), at(0)]));
        assert!(crosses_chunks(at(2), [at(1), at(0), at(-1)]));
    }
}
