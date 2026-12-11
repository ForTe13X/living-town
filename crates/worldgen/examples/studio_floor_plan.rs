//! Export an actual regional apartment stack for room-graph checks and an architectural plan.
use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};
use worldgen::{
    Point,
    regional::{RegionalWorld, STUDIO_REGION_GENERATOR_VERSION},
    storeys::{FloorCellKind, FloorEdgeKind},
};

fn output(dir: &Path, name: &str, header: &str) -> std::io::Result<BufWriter<File>> {
    let mut file = BufWriter::new(File::create(dir.join(name))?);
    writeln!(file, "{header}")?;
    Ok(file)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [directory, seed, x, y, tail @ ..] = args.as_slice() else {
        return Err("expected OUTPUT_DIRECTORY REGION_SEED ENTRANCE_X ENTRANCE_Y [VERSION]".into());
    };
    let version = match tail {
        [] => STUDIO_REGION_GENERATOR_VERSION,
        [value] => value.parse()?,
        _ => return Err("expected at most one generator version".into()),
    };
    let seed = seed.parse()?;
    let entrance = Point::new(x.parse()?, y.parse()?);
    let world = RegionalWorld::with_version(seed, version).ok_or("studio region unavailable")?;
    let building = world.studio_building_at(entrance).ok_or("no studio here")?;
    if building.site.entrance != entrance {
        return Err("supply the street entrance of the chosen studio building".into());
    }
    let plan = world
        .buildings_in_chunk(entrance.chunk())
        .into_iter()
        .find(|b| b.door == entrance)
        .ok_or("missing streamed building")?;
    let stack = plan.resolved_storeys.as_deref().ok_or("missing storeys")?;
    if plan.dwellings.len() != usize::from(building.site.units) {
        return Err("streamed dwellings differ from the regional catalogue".into());
    }
    let dir = Path::new(directory);
    fs::create_dir_all(dir)?;
    let mut site = output(
        dir,
        "site.csv",
        "seed,settlement,block_x,block_y,street_x,street_y,door_x,door_y,inward_x,inward_y,units",
    )?;
    writeln!(
        site,
        "{seed},{},{},{},{},{},{},{},{},{},{}",
        building.settlement,
        building.block.x,
        building.block.y,
        building.street.x,
        building.street.y,
        entrance.x,
        entrance.y,
        building.site.inward.x,
        building.site.inward.y,
        building.site.units
    )?;
    let mut cells = output(
        dir,
        "cells.csv",
        "level,x,y,kind,suite_door_x,suite_door_y,fixture,facing,stair",
    )?;
    let mut edges = output(dir, "edges.csv", "level,ax,ay,bx,by,kind,anchor_x,anchor_y")?;
    let mut flights = output(
        dir,
        "stairs.csv",
        "from_level,lower_x,lower_y,to_level,upper_x,upper_y",
    )?;
    let mut stairs = BTreeMap::new();
    for flight in &stack.stairs {
        let a = flight.lower;
        let b = flight.upper;
        writeln!(
            flights,
            "{},{},{},{},{},{}",
            a.level, a.point.x, a.point.y, b.level, b.point.x, b.point.y
        )?;
        stairs.insert((a.level, a.point), "lower");
        stairs.insert((b.level, b.point), "upper");
        for point in flight.treads {
            stairs.insert((a.level, point), "tread");
        }
    }
    let mut owners = BTreeMap::new();
    for dwelling in &plan.dwellings {
        let entrance = dwelling.entrance;
        for &p in dwelling
            .cells
            .iter()
            .chain(std::iter::once(&entrance.point))
        {
            if owners.insert((entrance.level, p), entrance.point).is_some() {
                return Err("overlapping private dwelling".into());
            }
        }
    }
    for floor in &stack.floors {
        let z = floor.level;
        let props: BTreeMap<_, _> = floor.props.iter().map(|p| (p.point, p)).collect();
        for cell in &floor.cells {
            let p = cell.point;
            let role = match cell.kind {
                FloorCellKind::Room(r) => format!("{r:?}"),
                other => format!("{other:?}"),
            };
            let owner = owners
                .get(&(z, p))
                .map_or_else(|| ",".to_owned(), |d| format!("{},{}", d.x, d.y));
            let fixture = props
                .get(&p)
                .map_or_else(|| ",".to_owned(), |f| format!("{:?},{}", f.role, f.facing));
            let stair = stairs.get(&(z, p)).copied().unwrap_or("");
            writeln!(
                cells,
                "{z},{},{},{role},{owner},{fixture},{stair}",
                p.x, p.y
            )?;
        }
        for edge in &floor.edges {
            let kind = match edge.kind {
                FloorEdgeKind::Wall => "Wall,,".to_owned(),
                FloorEdgeKind::Window => "Window,,".to_owned(),
                FloorEdgeKind::Door { anchor } => format!("Door,{},{}", anchor.x, anchor.y),
            };
            writeln!(
                edges,
                "{z},{},{},{},{},{kind}",
                edge.a.x, edge.a.y, edge.b.x, edge.b.y
            )?;
        }
    }
    site.flush()?;
    cells.flush()?;
    edges.flush()?;
    flights.flush()?;
    eprintln!(
        "Exported {} independent dwellings on {} levels.",
        plan.dwellings.len(),
        stack.floors.len()
    );
    Ok(())
}
