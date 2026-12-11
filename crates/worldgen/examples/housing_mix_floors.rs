//! Export both buildings, every floor, and actual dwelling doors for a fitted belt block.
use std::error::Error;
use std::io::{self, Write};

use worldgen::{
    Point,
    regional::{HOUSING_MIX_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::FloorCellKind,
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args.next().ok_or("expected seed x y")?.parse()?;
    let x = args.next().ok_or("missing block x")?.parse()?;
    let y = args.next().ok_or("missing block y")?.parse()?;
    if args.next().is_some() {
        return Err("expected seed x y".into());
    }
    let world = RegionalWorld::with_version(seed, HOUSING_MIX_REGION_GENERATOR_VERSION)
        .ok_or("unable to construct the housing-mix region")?;
    let pair = world
        .housing_mix_at(Point::new(x, y))
        .ok_or("no fitted pair on this block")?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "seed,settlement,building,before_units,units,level,x,y,cell,private_door,stair,fixture"
    )?;
    for (i, address) in pair.buildings.into_iter().enumerate() {
        let building = world
            .buildings_in_chunk(address.door.chunk())
            .into_iter()
            .find(|p| p.id == address.door)
            .ok_or("missing fitted building")?;
        let floors = building
            .resolved_storeys
            .as_ref()
            .ok_or("missing resolved floors")?;
        for floor in &floors.floors {
            for cell in &floor.cells {
                let kind = match cell.kind {
                    FloorCellKind::Room(role) => format!("{role:?}"),
                    other => format!("{other:?}"),
                };
                let at = cell.point;
                let door = building
                    .dwellings
                    .iter()
                    .any(|u| u.entrance.level == floor.level && u.entrance.point == at);
                let stair = floors.stairs.iter().any(|s| {
                    s.lower.level == floor.level && (s.lower.point == at || s.treads.contains(&at))
                        || s.upper.level == floor.level && s.upper.point == at
                });
                let fixture = floor
                    .props
                    .iter()
                    .find(|p| p.point == at)
                    .map_or_else(String::new, |p| format!("{:?}", p.role));
                writeln!(
                    out,
                    "{seed},{},{i},{},{},{},{},{},{kind},{door},{stair},{fixture}",
                    pair.settlement, address.before_units, address.units, floor.level, at.x, at.y
                )?;
            }
        }
    }
    out.flush()?;
    Ok(())
}
