//! Export urban street and floor cells, including private entries for the v23 dense plate.
use std::error::Error;
use std::io::{self, Write};

use worldgen::{
    region::SettlementKind,
    regional::{
        RegionalWorld, TractParcelKind, URBAN_DENSITY_REGION_GENERATOR_VERSION,
        URBAN_LINK_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, RoomNodeKind},
};

fn write_room_areas(
    out: &mut impl Write,
    version: u32,
    dense: bool,
    seeds: &[u64],
) -> Result<(), Box<dyn Error>> {
    let dimensions = if dense { ",width,depth" } else { "" };
    writeln!(
        out,
        "seed,settlement,entry_x,entry_y,level,zone,tiles{dimensions}"
    )?;
    for &seed in seeds {
        let world = RegionalWorld::with_version(seed, version).unwrap();
        for site in world.urban_districts() {
            for parcel in site
                .parcels
                .iter()
                .filter(|p| p.kind == TractParcelKind::Home)
            {
                let plan = parcel.plan().ok_or("Missing urban house")?;
                if dense && plan.dwellings.len() < 2 {
                    continue;
                }
                let storeys = plan.resolved_storeys.ok_or("Missing resolved house")?;
                for node in storeys.room_topology().nodes() {
                    if let RoomNodeKind::Room(role) = node.kind {
                        write!(
                            out,
                            "{seed},{},{},{},{},{role:?},{}",
                            site.settlement,
                            parcel.id.x,
                            parcel.id.y,
                            node.anchor.level,
                            node.cells.len()
                        )?;
                        if dense {
                            let (min_x, max_x, min_y, max_y) = node.cells.iter().fold(
                                (i32::MAX, i32::MIN, i32::MAX, i32::MIN),
                                |(left, right, top, bottom), p| {
                                    (left.min(p.x), right.max(p.x), top.min(p.y), bottom.max(p.y))
                                },
                            );
                            write!(out, ",{},{}", max_x - min_x + 1, max_y - min_y + 1)?;
                        }
                        writeln!(out)?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1).peekable();
    let mut out = io::BufWriter::new(io::stdout().lock());
    let dense = args.peek().is_some_and(|arg| arg == "--dense");
    if dense {
        args.next();
    }
    let version = if dense {
        URBAN_DENSITY_REGION_GENERATOR_VERSION
    } else {
        URBAN_LINK_REGION_GENERATOR_VERSION
    };
    if args.peek().is_some_and(|arg| arg == "--room-areas") {
        args.next();
        let seeds: Vec<u64> = args.map(|arg| arg.parse()).collect::<Result<_, _>>()?;
        let seeds: &[u64] = if seeds.is_empty() {
            &[42, 731, 20_261_117]
        } else {
            &seeds
        };
        return write_room_areas(&mut out, version, dense, seeds);
    }
    let seed = args.next().unwrap_or_else(|| "42".into()).parse()?;
    if args.next().is_some() {
        return Err("Expected one plate seed or --room-areas [seeds]".into());
    }
    let world = RegionalWorld::with_version(seed, version).unwrap();
    let site = world
        .urban_districts()
        .iter()
        .filter(|s| {
            if dense {
                s.dense_block().is_some()
            } else {
                s.tier == SettlementKind::Metro
            }
        })
        .min_by_key(|s| (s.tier != SettlementKind::Metro, s.settlement))
        .ok_or("No district fitted the selected plate")?;
    writeln!(out, "seed,settlement,x,y,layer,kind,entry_x,entry_y,stair")?;
    for (p, tile) in site.tiles() {
        writeln!(
            out,
            "{seed},{},{},{},site,{tile:?},,,",
            site.settlement, p.x, p.y
        )?;
    }
    for p in site.accesses {
        writeln!(
            out,
            "{seed},{},{},{},access,Road,,,",
            site.settlement, p.x, p.y
        )?;
    }
    for parcel in &site.parcels {
        let id = parcel.id;
        writeln!(
            out,
            "{seed},{},{},{},entry,{:?},{},{},",
            site.settlement, id.x, id.y, parcel.kind, id.x, id.y
        )?;
        let Some(plan) = parcel.plan() else { continue };
        if dense && plan.dwellings.len() > 1 {
            for unit in &plan.dwellings {
                let at = unit.entrance;
                writeln!(
                    out,
                    "{seed},{},{},{},unit,{},{},{},",
                    site.settlement, at.point.x, at.point.y, at.level, id.x, id.y
                )?;
            }
        }
        let floors = plan
            .resolved_storeys
            .as_ref()
            .ok_or("Missing resolved floors")?;
        for floor in &floors.floors {
            for cell in &floor.cells {
                let kind = match cell.kind {
                    FloorCellKind::Room(room) => format!("{room:?}"),
                    kind => format!("{kind:?}"),
                };
                let stair = floors.stairs.iter().any(|s| {
                    (s.lower.level == floor.level
                        && (s.lower.point == cell.point || s.treads.contains(&cell.point)))
                        || (s.upper.level == floor.level && s.upper.point == cell.point)
                });
                writeln!(
                    out,
                    "{seed},{},{},{},{},{kind},{},{},{stair}",
                    site.settlement, cell.point.x, cell.point.y, floor.level, id.x, id.y
                )?;
            }
        }
    }
    Ok(())
}
