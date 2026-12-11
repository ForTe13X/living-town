//! Export the work court together with the original farm compound and its road access.
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry},
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    Point, Terrain,
    regional::{FARM_WORK_COURT_REGION_GENERATOR_VERSION as VERSION, FarmsteadSite, RegionalWorld},
};

fn path(
    world: &RegionalWorld,
    start: Point,
    goal: Point,
    allowed: impl Fn(Point) -> bool,
) -> Vec<Point> {
    let mut parents = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(at) = queue.pop_front() {
        if at == goal {
            let mut route = vec![goal];
            while *route.last().unwrap() != start {
                route.push(parents[route.last().unwrap()]);
            }
            route.reverse();
            return route;
        }
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let p = Point::new(at.x + dx, at.y + dy);
            if p.x.abs_diff(start.x) > 48 || p.y.abs_diff(start.y) > 48 || !allowed(p) {
                continue;
            }
            let tile = world.tile(p);
            if (p == goal
                || matches!(tile.terrain, Terrain::Road | Terrain::Pavement) && tile.walkable())
                && !world.ground_detail_blocks_at(p)
                && let Entry::Vacant(parent) = parents.entry(p)
            {
                parent.insert(at);
                queue.push_back(p);
            }
        }
    }
    Vec::new()
}

fn export(out: &mut impl Write, world: &RegionalWorld, farm: FarmsteadSite) -> io::Result<()> {
    let court = world
        .farm_work_court(farm.id)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "farm has no fitted work court"))?;
    let mut row = |record: &str, label: &str, at: Point, to: Point, value: &str| {
        writeln!(
            out,
            "{record}\t{}\t{}\t{}\t0\t{}\t{}\t{label}\t{}\t{}\t{}\t{}\t{value}",
            world.seed(),
            farm.id.x,
            farm.id.y,
            court.bench.x,
            court.bench.y,
            at.x,
            at.y,
            to.x,
            to.y
        )
    };
    row(
        "court",
        &format!("{:?}", court.kind),
        court.apron,
        court.join,
        &format!("{};{}", court.width, court.depth),
    )?;
    let mut shells = BTreeMap::new();
    for (door, label) in [(farm.house, "House"), (farm.shed, "Shed")] {
        let building = world
            .buildings_in_chunk(door.chunk())
            .into_iter()
            .find(|p| p.id == door)
            .expect("farm building");
        shells.extend(building.tiles.into_iter().map(|p| (p, label)));
        row("door", label, door, door, "")?;
    }
    let mut extent: BTreeSet<_> = shells.keys().copied().collect();
    extent.extend([farm.access, farm.yard, court.apron, court.stand]);
    extent.extend(court.cells().map(|(p, _)| p));
    let min_x = extent.iter().map(|p| p.x).min().unwrap() - 4;
    let max_x = extent.iter().map(|p| p.x).max().unwrap() + 4;
    let min_y = extent.iter().map(|p| p.y).min().unwrap() - 4;
    let max_y = extent.iter().map(|p| p.y).max().unwrap() + 4;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let p = Point::new(x, y);
            let zone = if let Some(label) = shells.get(&p) {
                *label
            } else if world
                .farm_garden_cell(p)
                .is_some_and(|cell| cell.farm == farm.id)
            {
                "Kitchen garden"
            } else if court.zone_at(p).is_some() {
                continue;
            } else {
                match world.tile(p).terrain {
                    Terrain::Road if world.atlas().county_road(p) => "County road",
                    Terrain::Road => "Farm drive",
                    Terrain::Pavement => "Original apron or walk",
                    _ => continue,
                }
            };
            row("context", zone, p, p, "")?;
        }
    }
    for (p, zone) in court.cells() {
        row("zone", &format!("{zone:?}"), p, p, "")?;
    }
    row("access", "County access", farm.access, farm.access, "")?;
    row(
        "contact",
        "Working side",
        court.stand,
        court.bench,
        &court.facing.to_string(),
    )?;
    let on_original = |p| court.zone_at(p).is_none();
    let shed = path(world, farm.access, farm.shed, on_original);
    let mut work = path(world, farm.access, court.apron, on_original);
    let branch = path(world, court.join, court.stand, |p| {
        court.zone_at(p).is_some()
    });
    if shed.is_empty() || work.is_empty() || branch.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing signed farm approach",
        ));
    }
    work.extend(branch);
    for (route, label) in [(shed, "Shed approach"), (work, "Court work route")] {
        for pair in route.windows(2) {
            row("walk", label, pair[0], pair[1], "")?;
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args
        .next()
        .ok_or("usage: farm_work_court_plan SEED FARM_X FARM_Y [FARM_X FARM_Y ...]")?
        .parse()?;
    let world = RegionalWorld::with_version(seed, VERSION).ok_or("missing region")?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tbuilding_x\tbuilding_y\tlevel\tanchor_x\tanchor_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    while let Some(x) = args.next() {
        let id = Point::new(x.parse()?, args.next().ok_or("missing Y")?.parse()?);
        let farm = world
            .farmsteads()
            .iter()
            .find(|farm| farm.id == id)
            .ok_or("no farm at address")?;
        export(&mut out, &world, *farm)?;
    }
    out.flush()?;
    Ok(())
}
