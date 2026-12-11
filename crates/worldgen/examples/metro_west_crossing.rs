//! Audits existing v21 drivable routes against the detached cells of a metro land frame.
//! Local gate routes stay within one rejected square between two land components.
//! Stitched links start at the metro center and follow one existing inter-settlement edge.
//! The optional edge CSV contains only the verified positive witnesses.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    error::Error,
    fs::File,
    io::{self, BufRead, BufReader, BufWriter, Write},
};

use worldgen::{
    Point, Terrain,
    region::{LandUse, Settlement},
    regional::{RegionalWorld, TRACT_REGION_GENERATOR_VERSION},
};

const CELL: i32 = 1000;
const DIRS: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

#[derive(Default)]
struct Frame {
    metro: HashSet<Point>,
    candidates: HashSet<Point>,
    excluded: HashSet<Point>,
}

fn read_frame(path: &str, seed: u64) -> Result<BTreeMap<i32, Frame>, Box<dyn Error>> {
    let mut frames = BTreeMap::<_, Frame>::new();
    let mut lines = BufReader::new(File::open(path)?).lines();
    let header = lines.next().ok_or("missing survey header")??;
    if !header.trim_start_matches('\u{feff}').starts_with(
        "seed,phase,metro_id,metro_x,metro_y,radius_m,left,top,metro_probes,other_settlement_probes,pasture_probes,crop_probes,other_probes,relief_m,",
    ) {
        return Err("unexpected metro land-frame columns".into());
    }
    for line in lines {
        let line = line?;
        let mut row = line.split(',');
        if row.next().ok_or("missing seed")?.parse::<u64>()? != seed {
            continue;
        }
        let phase = row.next().ok_or("missing phase")?.parse::<i32>()?;
        let columns: Vec<i32> = row
            .skip(4)
            .take(8)
            .map(str::parse)
            .collect::<Result<_, _>>()?;
        let [left, top, metro, other, pasture, crop, protected, relief] = columns.as_slice() else {
            return Err("missing survey fields".into());
        };
        if metro + other + pasture + crop + protected != 16 {
            return Err("invalid probe total".into());
        }
        let frame = frames.entry(phase).or_default();
        let key = Point::new(*left, *top);
        if cell(phase, key) != key
            || frame.metro.contains(&key)
            || frame.candidates.contains(&key)
            || frame.excluded.contains(&key)
        {
            return Err("unexpected or repeated survey cell".into());
        }
        if *metro >= 8 {
            frame.metro.insert(key);
        } else if *other == 0 && pasture + crop >= 12 && *relief <= 15 {
            frame.candidates.insert(key);
        } else {
            frame.excluded.insert(key);
        }
    }
    if frames.is_empty() {
        return Err("seed not in frame".into());
    }
    Ok(frames)
}

fn neighbors(point: Point, step: i32) -> [Point; 4] {
    DIRS.map(|(dx, dy)| Point::new(point.x + step * dx, point.y + step * dy))
}

fn flood(seeds: &HashSet<Point>, allowed: &HashSet<Point>) -> HashSet<Point> {
    let mut pending: VecDeque<_> = seeds.iter().copied().collect();
    let mut reached = seeds.clone();
    while let Some(next) = pending.pop_front() {
        for point in neighbors(next, CELL) {
            if allowed.contains(&point) && reached.insert(point) {
                pending.push_back(point);
            }
        }
    }
    reached
}

fn largest_component(mut candidates: HashSet<Point>) -> HashSet<Point> {
    let mut largest = HashSet::new();
    while let Some(&first) = candidates.iter().next() {
        let found = flood(&HashSet::from([first]), &candidates);
        for point in &found {
            candidates.remove(point);
        }
        if (found.len(), found.iter().min()) > (largest.len(), largest.iter().min()) {
            largest = found;
        }
    }
    largest
}

fn cell(phase: i32, p: Point) -> Point {
    let round = |c: i32| (c - phase).div_euclid(CELL) * CELL + phase;
    Point::new(round(p.x), round(p.y))
}

fn drive(world: &RegionalWorld, p: Point, bridges: bool) -> bool {
    let tile = world.tile(p);
    p.in_bounds()
        && tile.walkable()
        && (tile.terrain == Terrain::Road || (bridges && tile.terrain == Terrain::Bridge))
}

fn gate_route(
    phase: i32,
    gate: Point,
    from: &HashSet<Point>,
    west: &HashSet<Point>,
    drive: impl Fn(Point) -> bool,
) -> Option<Vec<Point>> {
    let mut queue = VecDeque::new();
    let mut parent = HashMap::new();
    for (dx, dy) in DIRS {
        if !from.contains(&Point::new(gate.x + dx * CELL, gate.y + dy * CELL)) {
            continue;
        }
        for offset in 0..CELL {
            let x = if dx == 0 {
                offset
            } else if dx < 0 {
                0
            } else {
                CELL - 1
            };
            let y = if dy == 0 {
                offset
            } else if dy < 0 {
                0
            } else {
                CELL - 1
            };
            let p = Point::new(gate.x + x, gate.y + y);
            let outside = Point::new(p.x + dx, p.y + dy);
            if drive(p) && drive(outside) && !parent.contains_key(&p) {
                parent.insert(p, outside);
                queue.push_back(p);
            }
        }
    }
    while let Some(point) = queue.pop_front() {
        for next in neighbors(point, 1) {
            let owner = cell(phase, next);
            if west.contains(&owner) && drive(next) {
                let mut route = vec![next, point];
                let mut at = parent[&point];
                while cell(phase, at) == gate {
                    route.push(at);
                    at = parent[&at];
                }
                route.push(at);
                route.reverse();
                return Some(route);
            }
            if owner == gate && !parent.contains_key(&next) && drive(next) {
                parent.insert(next, point);
                queue.push_back(next);
            }
        }
    }
    None
}

fn describe_route(world: &RegionalWorld, route: &[Point]) -> usize {
    let mut ground = [0usize; 6];
    let mut previous = None::<u16>;
    let mut min = u16::MAX;
    let mut max = 0;
    let mut adjacent_step = 0;
    let mut bridge_runs = Vec::new();
    let mut bridge_start = None;
    let mut spans = BTreeMap::new();
    for (index, &p) in route.iter().enumerate() {
        assert!(drive(world, p, true));
        assert!(index == 0 || neighbors(route[index - 1], 1).contains(&p));
        let sample = world.atlas().sample(p).unwrap();
        let height = sample.elevation_m;
        min = min.min(height);
        max = max.max(height);
        if let Some(previous) = previous.replace(height) {
            adjacent_step = adjacent_step.max(height.abs_diff(previous));
        }
        let bridge = world.tile(p).terrain == Terrain::Bridge;
        if bridge {
            ground[0] += 1;
            if spans
                .entry(p.chunk())
                .or_insert_with(|| world.bridge_spans_in_chunk(p.chunk()))
                .iter()
                .any(|span| span.covers_tile(p))
            {
                ground[5] += 1;
            }
            bridge_start.get_or_insert(index);
        } else if let Some(first) = bridge_start.take() {
            bridge_runs.push((route[first], route[index - 1], index - first));
        }
        if !world.atlas().is_dry_ground(p) {
            ground[1] += 1;
        }
        if sample.land_use == LandUse::Wetland {
            ground[2] += 1;
        }
        if sample.water {
            ground[3] += 1;
        }
        if world.atlas().county_road(p) {
            ground[4] += 1;
        }
    }
    if let Some(first) = bridge_start {
        bridge_runs.push((route[first], *route.last().unwrap(), route.len() - first));
    }
    let [bridges, nondry, wetlands, water, county, analytic] = ground;
    println!(
        "  points={} steps={} start={:?} end={:?} dry_ends={}+{} bridge_tiles={bridges} analytic_span_tiles={analytic} non_dry={nondry} wetland={wetlands} water={water} county_geometry_tiles={county} ground_elevation={min}..{max} max_ground_step={adjacent_step} bridge_runs={bridge_runs:?}",
        route.len(),
        route.len() - 1,
        route[0],
        route.last().unwrap(),
        world.atlas().is_dry_ground(route[0]),
        world.atlas().is_dry_ground(*route.last().unwrap()),
    );
    bridges
}

struct Edge<'a> {
    source: &'a str,
    gate: Option<Point>,
    link: Option<(u32, u32)>,
    route: &'a [Point],
    bridge_tiles: usize,
}

fn write_edge(out: &mut impl Write, seed: u64, phase: i32, edge: Edge<'_>) -> io::Result<()> {
    let start = edge.route[0];
    let end = *edge.route.last().unwrap();
    let from = cell(phase, start);
    let to = cell(phase, end);
    let gate = edge
        .gate
        .map_or_else(|| ",".into(), |p| format!("{},{}", p.x, p.y));
    let link = edge
        .link
        .map_or_else(|| ",".into(), |(a, b)| format!("{a},{b}"));
    writeln!(
        out,
        "{seed},{phase},{},{gate},{link},{},{},{},{},{},{},{},{},{},{}",
        edge.source,
        from.x,
        from.y,
        to.x,
        to.y,
        start.x,
        start.y,
        end.x,
        end.y,
        edge.route.len() - 1,
        edge.bridge_tiles,
    )
}

fn audit(
    world: &RegionalWorld,
    metro: Settlement,
    phase: i32,
    frame: Frame,
    mut edges: Option<&mut BufWriter<File>>,
) -> io::Result<()> {
    let from = flood(&frame.metro, &frame.candidates);
    let west = largest_component(frame.candidates.difference(&from).copied().collect());
    let gates: BTreeSet<_> = frame
        .excluded
        .iter()
        .copied()
        .filter(|&p| {
            let nearest = neighbors(p, CELL);
            nearest.iter().any(|p| from.contains(p)) && nearest.iter().any(|p| west.contains(p))
        })
        .collect();
    println!(
        "seed={} phase={phase} eligible={} connected={} largest_detached={} direct_gate_cells={}",
        world.seed(),
        frame.candidates.len(),
        from.len() - frame.metro.len(),
        west.len(),
        gates.len(),
    );
    let mut crossed = 0;
    for &gate in &gates {
        let trace = gate_route(phase, gate, &from, &west, |p| drive(world, p, true));
        let road_only = gate_route(phase, gate, &from, &west, |p| drive(world, p, false)).is_some();
        println!(
            "gate={gate:?} drivable={} with_bridges_removed={road_only}",
            trace.is_some()
        );
        if let Some(route) = trace {
            crossed += 1;
            let bridge_tiles = describe_route(world, &route);
            if let Some(out) = &mut edges {
                write_edge(
                    *out,
                    world.seed(),
                    phase,
                    Edge {
                        source: "local_gate",
                        gate: Some(gate),
                        link: None,
                        route: &route,
                        bridge_tiles,
                    },
                )?;
            }
        }
    }

    let mut direct = 0;
    for link in world.atlas().roads() {
        let target = match (link.from == metro.id, link.to == metro.id) {
            (true, false) => link.to,
            (false, true) => link.from,
            _ => continue,
        };
        let Some(path) = world.road_link_route(metro.id, target) else {
            continue;
        };
        if path.first() != Some(&metro.center) {
            continue;
        }
        let arrival = path
            .iter()
            .take_while(|p| drive(world, **p, true))
            .position(|&p| west.contains(&cell(phase, p)) && world.atlas().is_dry_ground(p));
        if let Some(arrival) = arrival {
            direct += 1;
            let route = &path[..=arrival];
            let crossed_gates: BTreeSet<_> = route
                .iter()
                .map(|&p| cell(phase, p))
                .filter(|p| gates.contains(p))
                .collect();
            let road_only = route.iter().all(|&p| drive(world, p, false));
            println!(
                "direct_stitched_link={}→{target} gate_cells={crossed_gates:?} with_bridges_removed={road_only}",
                metro.id
            );
            let bridge_tiles = describe_route(world, route);
            if let Some(out) = &mut edges {
                write_edge(
                    *out,
                    world.seed(),
                    phase,
                    Edge {
                        source: "metro_stitched_link",
                        gate: None,
                        link: Some((metro.id, target)),
                        route,
                        bridge_tiles,
                    },
                )?;
            }
        }
    }
    println!("summary gate_crossings={crossed} direct_stitched_links_from_metro={direct}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_one_metre_gap_blocks_the_same_gate_trace() {
        let from = HashSet::from([Point::new(-1_000, -1_000)]);
        let gate = Point::new(0, -1_000);
        let west = HashSet::from([Point::new(1_000, -1_000)]);
        let corridor = |p: Point| p.y == -900 && (-1..=1_000).contains(&p.x);
        let result = gate_route(0, gate, &from, &west, corridor).unwrap();
        assert_eq!(result[0], Point::new(-1, -900));
        assert_eq!(result.last(), Some(&Point::new(1_000, -900)));
        assert_eq!(result.len(), 1_002);
        assert!(gate_route(0, gate, &from, &west, |p| corridor(p) && p.x != 500).is_none());
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1).peekable();
    let input = args
        .next()
        .ok_or("usage: metro_west_crossing METRO_LAND_FRAME.csv [seed] [--edges OUTPUT.csv]")?;
    let seed = if args.peek().is_some_and(|arg| !arg.starts_with("--")) {
        args.next().unwrap().parse()?
    } else {
        20_261_117
    };
    let mut edges = match args.next().as_deref() {
        Some("--edges") => {
            let path = args.next().ok_or("missing edge CSV filename")?;
            let mut out = BufWriter::new(File::create(path)?);
            writeln!(
                out,
                "seed,phase_m,source,gate_left,gate_top,road_from,road_to,from_cell_left,from_cell_top,to_cell_left,to_cell_top,start_x,start_y,end_x,end_y,road_steps,bridge_tiles"
            )?;
            Some(out)
        }
        Some(_) => return Err("unexpected arguments after seed".into()),
        None => None,
    };
    if args.next().is_some() {
        return Err("unexpected arguments after edge CSV filename".into());
    }
    let frames = read_frame(&input, seed)?;
    let world = RegionalWorld::with_version(seed, TRACT_REGION_GENERATOR_VERSION)
        .ok_or("v21 world did not build")?;
    let metro = *world
        .atlas()
        .settlements()
        .iter()
        .find(|a| a.kind == worldgen::region::SettlementKind::Metro)
        .ok_or("missing metro")?;
    for (phase, frame) in frames {
        audit(&world, metro, phase, frame, edges.as_mut())?;
    }
    if let Some(mut out) = edges {
        out.flush()?;
    }
    Ok(())
}
