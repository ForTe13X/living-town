//! Export both floor masks and their physical edges from matched v25/v26 street rows.
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    fs::{self, File},
    io::{BufRead, BufReader, BufWriter, Write},
    path::Path,
};
use worldgen::{
    ChunkCoord, Point,
    region::SettlementKind,
    regional::{
        ATTACHED_HOMES_REGION_GENERATOR_VERSION, COMPACT_ATTACHED_REGION_GENERATOR_VERSION,
        RegionalWorld,
    },
    storeys::{FloorCellKind, FloorEdgeKind},
};

fn output(dir: &Path, name: &str, header: &str) -> std::io::Result<BufWriter<File>> {
    let mut writer = BufWriter::new(File::create(dir.join(name))?);
    writeln!(writer, "{header}")?;
    Ok(writer)
}

type Sites = BTreeMap<(u64, u32, Point), Point>;

fn archived_sites(catalogue: &str) -> Result<Sites, Box<dyn Error>> {
    let mut rows = BTreeMap::new();
    let mut sites = BufReader::new(File::open(catalogue)?).lines();
    let header = sites.next().ok_or("empty study catalogue")??;
    if !header.starts_with("seed,settlement,block_x,block_y,index,door_x,door_y,") {
        return Err("unexpected study catalogue".into());
    }
    for line in sites {
        let line = line?;
        let cols: Vec<_> = line.split(',').take(7).collect();
        if cols.len() != 7 {
            return Err("truncated study site".into());
        }
        if cols[4] == "0" {
            let seed = cols[0].parse::<u64>()?;
            let id = cols[1].parse::<u32>()?;
            let block = Point::new(cols[2].parse()?, cols[3].parse()?);
            let old_door = Point::new(cols[5].parse()?, cols[6].parse()?);
            if rows.insert((seed, id, block), old_door).is_some() {
                return Err("duplicate study row".into());
            }
        }
    }
    Ok(rows)
}

fn withheld_sites(seed: u64) -> Result<Sites, Box<dyn Error>> {
    let world = RegionalWorld::with_version(seed, ATTACHED_HOMES_REGION_GENERATOR_VERSION)
        .ok_or("v25 unavailable")?;
    let mut sites = Sites::new();
    // Fix geography using the atlas before querying the architectural output:
    // two 1 km squares, halfway east and west of each metro center.
    for city in world
        .atlas()
        .settlements()
        .iter()
        .filter(|s| s.kind == SettlementKind::Metro)
    {
        for direction in [-1, 1] {
            let x = city.center.x + direction * city.radius / 2 - 500;
            let y = city.center.y - 500;
            let first = Point::new(x, y).chunk();
            let last = Point::new(x + 999, y + 999).chunk();
            for cy in first.y..=last.y {
                for cx in first.x..=last.x {
                    let chunk = ChunkCoord::new(cx, cy);
                    for p in world.buildings_in_chunk(chunk) {
                        if p.door.chunk() == chunk
                            && (x..x + 1000).contains(&p.door.x)
                            && (y..y + 1000).contains(&p.door.y)
                            && let Some(row) = world.attached_homes_at(p.door)
                            && row.bays.iter().any(|b| b.door == p.door)
                        {
                            sites
                                .entry((seed, row.settlement, row.block))
                                .or_insert(p.door);
                        }
                    }
                }
            }
        }
    }
    Ok(sites)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (rows, directory) = match args.as_slice() {
        [catalogue, dir] => (archived_sites(catalogue)?, dir),
        [flag, seed, dir] if flag == "--withheld" => (withheld_sites(seed.parse()?)?, dir),
        _ => return Err("expected bays.csv DIRECTORY or --withheld SEED DIRECTORY".into()),
    };
    let dir = Path::new(directory);
    fs::create_dir_all(dir)?;
    let mut homes = output(
        dir,
        "homes.csv",
        "id,seed,settlement,block_x,block_y,index,old_front_x,old_front_y,front_x,front_y,rear_x,rear_y,sidewalk_x,sidewalk_y,min_x,min_y,max_x,max_y,west_shift,east_shift,stair_lower_x,stair_lower_y,stair_upper_x,stair_upper_y,old_grade_cells,old_upper_cells",
    )?;
    let mut cells = output(dir, "cells.csv", "id,level,x,y,kind,fixture,stair")?;
    let mut edges = output(dir, "edges.csv", "id,level,ax,ay,bx,by,kind")?;
    let mut index = 0;
    for seed in rows.keys().map(|key| key.0).collect::<BTreeSet<_>>() {
        let previous = RegionalWorld::with_version(seed, ATTACHED_HOMES_REGION_GENERATOR_VERSION)
            .ok_or("v25 unavailable")?;
        let current = RegionalWorld::with_version(seed, COMPACT_ATTACHED_REGION_GENERATOR_VERSION)
            .ok_or("v26 unavailable")?;
        for (&(_, settlement, block), &point) in rows.iter().filter(|(key, _)| key.0 == seed) {
            let before = previous.attached_homes_at(point).ok_or("missing v25 row")?;
            let after = current
                .attached_homes_at(point)
                .ok_or("missing compact row")?;
            assert_eq!((after.settlement, after.block), (settlement, block));
            assert_eq!(after.previous, before.previous);
            assert_eq!(after.bays.len(), before.bays.len());
            for (i, (old, bay)) in before.bays.iter().zip(after.bays.iter()).enumerate() {
                let stack = |world: &RegionalWorld, at: Point| {
                    world
                        .buildings_in_chunk(at.chunk())
                        .into_iter()
                        .find(|p| p.door == at)
                        .and_then(|p| p.resolved_storeys)
                        .ok_or("missing private stack")
                };
                let old_stack = stack(&previous, old.door)?;
                let floors = stack(&current, bay.door)?;
                let [stair] = floors.stairs[..] else {
                    return Err("expected one private stair".into());
                };
                assert!(bay.compact);
                let old_area = |level| old_stack.floor(level).unwrap().cells.len();
                writeln!(
                    homes,
                    "{index},{seed},{settlement},{},{},{i},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    block.x,
                    block.y,
                    old.door.x,
                    old.door.y,
                    bay.door.x,
                    bay.door.y,
                    bay.rear_door.x,
                    bay.rear_door.y,
                    bay.sidewalk.x,
                    bay.sidewalk.y,
                    bay.min.x,
                    bay.min.y,
                    bay.max.x,
                    bay.max.y,
                    bay.rear_wall_offsets[0],
                    bay.rear_wall_offsets[1],
                    stair.lower.point.x,
                    stair.lower.point.y,
                    stair.upper.point.x,
                    stair.upper.point.y,
                    old_area(0),
                    old_area(1)
                )?;
                for floor in &floors.floors {
                    for cell in &floor.cells {
                        let p = cell.point;
                        let role = match cell.kind {
                            FloorCellKind::Room(role) => format!("{role:?}"),
                            kind => format!("{kind:?}"),
                        };
                        let prop = floor
                            .props
                            .iter()
                            .find(|s| s.point == p)
                            .map_or_else(String::new, |slot| format!("{:?}", slot.role));
                        let step = if floor.level == 0 && stair.treads.contains(&p) {
                            "tread"
                        } else if floor.level == 0 && stair.lower.point == p {
                            "lower"
                        } else if floor.level == 1 && stair.upper.point == p {
                            "upper"
                        } else {
                            ""
                        };
                        writeln!(
                            cells,
                            "{index},{},{},{},{role},{prop},{step}",
                            floor.level, p.x, p.y
                        )?;
                    }
                    for edge in &floor.edges {
                        let role = match edge.kind {
                            FloorEdgeKind::Wall => "Wall",
                            FloorEdgeKind::Window => "Window",
                            FloorEdgeKind::Door { .. } => "Door",
                        };
                        writeln!(
                            edges,
                            "{index},{},{},{},{},{},{role}",
                            floor.level, edge.a.x, edge.a.y, edge.b.x, edge.b.y
                        )?;
                    }
                }
                index += 1;
            }
        }
    }
    homes.flush()?;
    cells.flush()?;
    edges.flush()?;
    eprintln!(
        "Exported {index} homes at {} preselected frontages.",
        rows.len()
    );
    Ok(())
}
