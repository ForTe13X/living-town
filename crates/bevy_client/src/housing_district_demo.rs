use super::{
    ActiveKit, Expedition, Sandbox, capture_frame, finished_demo_capture, ground, manhattan,
    resident_zoom,
};
use bevy::prelude::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    fs,
    time::SystemTime,
};
use worldgen::{
    Chunk, ChunkCoord, Feature, Point, Terrain,
    regional::{
        HOUSING_MIX_REGION_GENERATOR_VERSION, HousingMixBuilding, HousingMixKind, RegionalWorld,
    },
};

const DOORS: [Point; 2] = [Point::new(52266, -212894), Point::new(52554, -213055)];
pub(super) const STUDY_SEED: u64 = 42;
const METRES: usize = 446;
const STILLS: [&str; 5] = [
    "01-first-duplex-and-sidewalk.png",
    "02-leaving-the-first-block.png",
    "03-through-the-district.png",
    "04-approaching-the-next-block.png",
    "05-second-duplex-and-sidewalk.png",
];

fn public(terrain: Terrain) -> bool {
    matches!(terrain, Terrain::Road | Terrain::Pavement | Terrain::Bridge)
}

fn address(world: &RegionalWorld, door: Point) -> Option<HousingMixBuilding> {
    let address = world.housing_mix_building_at(door)?;
    (address.kind == HousingMixKind::Duplex
        && address.units == 2
        && world.tile(door).feature == Some(Feature::Door)
        && world.tile(address.sidewalk).terrain == Terrain::Pavement
        && world
            .buildings_in_chunk(door.chunk())
            .iter()
            .any(|p| p.id == door && p.dwellings.len() == 2))
    .then_some(address)
}

/// A cardinal route as short as the Manhattan separation is globally shortest.
/// Such a route must stay within the two sidewalks' inclusive rectangle.
fn public_route(world: &RegionalWorld, from: Point, to: Point) -> Option<Vec<Point>> {
    let min = Point::new(from.x.min(to.x), from.y.min(to.y));
    let max = Point::new(from.x.max(to.x), from.y.max(to.y));
    let mut chunks: HashMap<ChunkCoord, Chunk> = HashMap::new();
    let mut visited = HashMap::from([(from, from)]);
    let mut frontier = VecDeque::from([from]);
    while let Some(p) = frontier.pop_front() {
        if p == to {
            let mut route = vec![to];
            while *route.last()? != from {
                route.push(visited[route.last()?]);
            }
            route.reverse();
            return (route.len() - 1 == manhattan(from, to) as usize).then_some(route);
        }
        for (dx, dy) in [(1, 0), (0, -1), (-1, 0), (0, 1)] {
            let next = Point::new(p.x + dx, p.y + dy);
            if next.x < min.x || next.x > max.x || next.y < min.y || next.y > max.y {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(v) = visited.entry(next) {
                let chunk = chunks
                    .entry(next.chunk())
                    .or_insert_with_key(|&coord| world.chunk(coord));
                let tile = chunk.tile(next)?;
                if public(tile.terrain) && tile.walkable() {
                    v.insert(p);
                    frontier.push_back(next);
                }
            }
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Walking,
    Framing,
    Holding,
    Finishing,
}

#[derive(Resource)]
pub(super) struct DistrictWalk {
    addresses: [HousingMixBuilding; 2],
    route: Vec<Point>,
    trace: Vec<Point>,
    surfaces: [usize; 3],
    stops: [usize; 5],
    stop: usize,
    phase: Phase,
    delay: f32,
    start: SystemTime,
    photos: Vec<Value>,
}

impl DistrictWalk {
    pub(super) fn build(seed: u64) -> Result<(Sandbox, Self), &'static str> {
        if seed != STUDY_SEED {
            return Err("this mapped 446 m walk is available on seed 42");
        }
        let world = RegionalWorld::with_version(seed, HOUSING_MIX_REGION_GENERATOR_VERSION)
            .ok_or("generator v24 is unavailable")?;
        let [first, last] = DOORS;
        let first = address(&world, first).ok_or("the first duplex or sidewalk is absent")?;
        let last = address(&world, last).ok_or("the destination duplex or sidewalk is absent")?;
        let route = public_route(&world, first.sidewalk, last.sidewalk)
            .filter(|path| path.len() == METRES + 1)
            .ok_or("no shortest 446 m public route connects these sidewalks")?;
        let stops = stops(&route);
        let world =
            Sandbox::from_region_at(world, first.sidewalk).ok_or("starting sidewalk is blocked")?;
        Ok((
            world,
            Self {
                addresses: [first, last],
                route,
                trace: vec![first.sidewalk],
                surfaces: [0; 3],
                stops,
                stop: 0,
                phase: Phase::Walking,
                delay: 0.0,
                start: SystemTime::now(),
                photos: Vec::new(),
            },
        ))
    }

    fn observe(&mut self, world: &Sandbox) -> Result<(), &'static str> {
        let p = world.player();
        if self.trace.last() == Some(&p) {
            return Ok(());
        }
        if self.route.get(self.trace.len()) != Some(&p)
            || world.player_level() != 0
            || manhattan(p, *self.trace.last().ok_or("missing departure")?) != 1
            || !world.is_walkable(p)
            || world.active_interior().is_some()
        {
            return Err("player left the scheduled public route");
        }
        let idx = match world.tile(p).terrain {
            Terrain::Pavement => 0,
            Terrain::Road => 1,
            Terrain::Bridge => 2,
            _ => return Err("player stepped off the public surface"),
        };
        self.surfaces[idx] += 1;
        self.trace.push(p);
        Ok(())
    }

    fn frame(&self, expedition: &mut Expedition) {
        let p = expedition.world.player();
        let index = self.stops[self.stop];
        let (target, zoom) = match self.stop {
            0 => (self.addresses[0].door, 1.85),
            4 => (self.addresses[1].door, 1.85),
            _ => (self.route[(index + 5).min(self.route.len() - 1)], 2.12),
        };
        let focus = ground(p).lerp(ground(target), 0.66) + Vec3::Y * 1.4;
        expedition.camera_focus = Some(focus);
        expedition.zoom = resident_zoom(p, focus, zoom).max(0.6);
        expedition.status = match self.stop {
            0 => "Leaving the duplex on its public sidewalk.".into(),
            4 => "446 m on foot. The second duplex opens onto this sidewalk.".into(),
            _ => format!("{index} m of 446 m on the public streets."),
        };
    }

    fn report(&self, expedition: &Expedition, kit: &str) -> Result<(), &'static str> {
        if self.trace != self.route
            || self.photos.len() != STILLS.len()
            || self.surfaces.iter().sum::<usize>() != METRES
            || expedition.origin_shifts == 0
            || expedition.evictions == 0
        {
            return Err("walk, streaming or capture evidence is incomplete");
        }
        let seams = self
            .trace
            .windows(2)
            .filter(|p| p[0].chunk() != p[1].chunk())
            .count();
        let chunks: BTreeSet<_> = self.trace.iter().map(|p| p.chunk()).collect();
        let report = json!({
            "seed":expedition.world.seed(),"generator":expedition.world.generation_version(),"kit":kit,
            "addresses":self.addresses.map(|a| json!({"door":a.door,"approach":a.approach,"sidewalk":a.sidewalk,
                "previousDwellings":a.before_units,"dwellings":a.units,"kind":"Duplex"})),
            "walkingSteps": self.trace.len()-1, "shortestPublicMetres":self.route.len()-1,
            "manhattanLowerBound":manhattan(self.route[0],*self.route.last().unwrap()),
            "surfaceSteps":{"pavement":self.surfaces[0],"road":self.surfaces[1],"bridge":self.surfaces[2]},
            "exactPlayerTrace":self.trace,"chunkBoundarySteps":seams,"distinctWalkedChunks":chunks.len(),
            "originShifts":expedition.origin_shifts,"evictedChunkViews":expedition.evictions,"captures":self.photos,
        });
        fs::write(
            expedition.capture_dir.join("housing-district-report.json"),
            report.to_string(),
        )
        .map_err(|_| "cannot write district report")
    }
}

/// Pick real turns spaced across the walk, falling back to the middle of long straight runs.
fn stops(route: &[Point]) -> [usize; 5] {
    let end = route.len() - 1;
    let direction = |a: Point, b: Point| (b.x - a.x, b.y - a.y);
    let mut stops = [0; 5];
    for (i, stop) in stops.iter_mut().enumerate().take(4).skip(1) {
        let target = end * i / 4;
        *stop = (target - end / 10..=target + end / 10)
            .filter(|&n| direction(route[n - 1], route[n]) != direction(route[n], route[n + 1]))
            .min_by_key(|&n| n.abs_diff(target))
            .unwrap_or(target);
    }
    stops[4] = end;
    stops
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<DistrictWalk>>,
    kit: Res<ActiveKit>,
    mut expedition: ResMut<Expedition>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut walk) = demo else { return };
    let result = tick(
        &mut commands,
        time.delta_secs(),
        &mut walk,
        &mut expedition,
        kit.0.name(),
    );
    match result {
        Ok(true) => {
            exit.write(AppExit::Success);
        }
        Err(error) => {
            eprintln!("District walk failed: {error}");
            exit.write(AppExit::error());
        }
        Ok(false) => {}
    }
}

fn tick(
    commands: &mut Commands,
    dt: f32,
    walk: &mut DistrictWalk,
    expedition: &mut Expedition,
    kit: &str,
) -> Result<bool, &'static str> {
    walk.observe(&expedition.world)?;
    if !expedition.path.is_empty() {
        return Ok(false);
    }
    walk.delay -= dt;
    if walk.phase == Phase::Finishing {
        if STILLS
            .iter()
            .all(|name| finished_demo_capture(&expedition.capture_dir.join(name), walk.start))
        {
            return Ok(true);
        }
        if walk.delay <= 0.0 {
            return Err("district screenshots did not finish");
        }
        return Ok(false);
    }
    if walk.delay > 0.0 {
        return Ok(false);
    }
    let index = walk.stops[walk.stop];
    if walk.trace.len() != index + 1 {
        return Err("the walker stopped before the next waypoint");
    }
    match walk.phase {
        Phase::Walking => {
            walk.frame(expedition);
            walk.phase = Phase::Framing;
            walk.delay = 0.9;
        }
        Phase::Framing => {
            let name = STILLS[walk.stop];
            expedition.camera_snap = true;
            capture_frame(commands, expedition, name);
            walk.photos.push(
                json!({"image":name,"position": expedition.world.player(),"metresWalked":index}),
            );
            walk.phase = Phase::Holding;
            walk.delay = 0.26;
        }
        Phase::Holding if walk.stop + 1 == walk.stops.len() => {
            walk.report(expedition, kit)?;
            walk.phase = Phase::Finishing;
            walk.delay = 10.0;
        }
        Phase::Holding => {
            walk.stop += 1;
            expedition.camera_focus = None;
            expedition.path = walk.route[index + 1..=walk.stops[walk.stop]]
                .iter()
                .copied()
                .collect();
            expedition.status = "Walking toward the second duplex.".into();
            walk.phase = Phase::Walking;
        }
        Phase::Finishing => unreachable!(),
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_duplexes_have_a_globally_shortest_public_connection() {
        assert!(DistrictWalk::build(101).is_err());
        let (world, walk) = DistrictWalk::build(42).expect("446 m connected district route");
        assert_eq!(world.player(), Point::new(52266, -212891));
        assert_eq!(walk.route.last(), Some(&Point::new(52554, -213049)));
        assert!(
            walk.route
                .windows(2)
                .all(|steps| manhattan(steps[0], steps[1]) == 1)
        );
        assert_eq!(
            walk.route.len() - 1,
            manhattan(walk.route[0], walk.route[METRES]) as usize
        );
        assert!(walk.stops.windows(2).all(|stops| stops[0] < stops[1]));
    }
}
