//! Export both sides of the stepped party wall actually visited by the native walk.
use std::{
    error::Error,
    io::{self, Write},
};
use worldgen::{
    Point,
    regional::{ATTACHED_HOMES_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::FloorCellKind,
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args.next().ok_or("expected seed and world x y")?.parse()?;
    let x = args.next().ok_or("missing world x")?.parse()?;
    let y = args.next().ok_or("missing world y")?.parse()?;
    if args.next().is_some() {
        return Err("expected seed and world x y".into());
    }
    let world = RegionalWorld::with_version(seed, ATTACHED_HOMES_REGION_GENERATOR_VERSION)
        .ok_or("missing row region")?;
    let row = world
        .attached_homes_at(Point::new(x, y))
        .ok_or("no attached street frontage here")?;
    let pair = row
        .bays
        .windows(2)
        .find(|pair| pair[0].rear_wall_offsets[1] != 0)
        .ok_or("no stepped party wall in this group")?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "seed,settlement,west_to_east,door_x,door_y,rear_door_x,rear_door_y,nominal_min_x,nominal_max_x,jog_depth,east_offset,level,world_x,world_y,depth_from_street,cell,fixture,stair"
    )?;
    for (i, bay) in pair.iter().enumerate() {
        let plan = world
            .buildings_in_chunk(bay.door.chunk())
            .into_iter()
            .find(|p| p.id == bay.door)
            .ok_or("missing attached home")?;
        let structure = plan.resolved_storeys.ok_or("missing floors")?;
        let flight = structure.stairs.first().ok_or("missing private stair")?;
        let facing = (bay.rear_door.y - bay.door.y).signum();
        for floor in structure.floors {
            for cell in &floor.cells {
                let p = cell.point;
                let kind = match cell.kind {
                    FloorCellKind::Room(room) => format!("{room:?}"),
                    kind => format!("{kind:?}"),
                };
                let fixture = floor
                    .props
                    .iter()
                    .find(|s| s.point == p)
                    .map_or_else(String::new, |s| format!("{:?}", s.role));
                let stair = if flight.lower.level == floor.level && flight.lower.point == p {
                    "lower"
                } else if flight.upper.level == floor.level && flight.upper.point == p {
                    "upper"
                } else if flight.treads.contains(&p) && floor.level == flight.lower.level {
                    "tread"
                } else {
                    ""
                };
                writeln!(
                    out,
                    "{seed},{},{i},{},{},{},{},{},{},{},{},{},{},{},{},{kind},{fixture},{stair}",
                    row.settlement,
                    bay.door.x,
                    bay.door.y,
                    bay.rear_door.x,
                    bay.rear_door.y,
                    bay.min.x,
                    bay.max.x,
                    bay.jog_start,
                    bay.rear_wall_offsets[1],
                    floor.level,
                    p.x,
                    p.y,
                    (p.y - bay.door.y) * facing
                )?;
            }
        }
    }
    out.flush()?;
    Ok(())
}
