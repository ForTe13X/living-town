//! Export one generated compact or dining hotel for the segmentation survey.
use std::error::Error;
use std::io::{self, BufWriter, Write};
use worldgen::{
    Point,
    hall_hotel::{HallHotelProgram, HallHotelSite, HallHotelSpace},
    regional::{HALL_HOTEL_REGION_GENERATOR_VERSION, REGION_GENERATOR_VERSION},
    storeys::{FloorEdgeKind, StoreyPosition},
};

fn role(space: HallHotelSpace) -> (&'static str, Option<u8>) {
    use HallHotelSpace::*;
    match space {
        Hall => ("Hall", None),
        Guest { index } => ("Guest", Some(index)),
        Bath { index } => ("Bath", Some(index)),
        Office => ("Office", None),
        Storage => ("Storage", None),
        Kitchen => ("Kitchen", None),
        Dining => ("Dining", None),
        StaffBath => ("StaffBath", None),
        StaffRest => ("StaffRest", None),
        StaffLiving => ("StaffLiving", None),
        Laundry => ("Laundry", None),
    }
}
fn coordinate(p: Option<Point>) -> String {
    p.map_or_else(|| "\t".into(), |a| format!("{}\t{}", a.x, a.y))
}
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [seed, x, y, dx, dy, program, revision @ ..] = args.as_slice() else {
        return Err("usage: hall_hotel_floor_plan SEED ENTRY_X ENTRY_Y INWARD_X INWARD_Y Compact32|Dining34 [VERSION]".into());
    };
    let version = match revision {
        [] => HALL_HOTEL_REGION_GENERATOR_VERSION,
        [value] => value.parse()?,
        _ => return Err("expected at most one generator version".into()),
    };
    if !(HALL_HOTEL_REGION_GENERATOR_VERSION..=REGION_GENERATOR_VERSION).contains(&version) {
        return Err("unsupported hotel version".into());
    }
    let program = match program.as_str() {
        "Compact32" => HallHotelProgram::Compact32,
        "Dining34" => HallHotelProgram::Dining34,
        _ => return Err("expected Compact32 or Dining34".into()),
    };
    let seed = seed.parse()?;
    let site = HallHotelSite {
        program,
        entrance: Point::new(x.parse()?, y.parse()?),
        inward: Point::new(dx.parse()?, dy.parse()?),
    };
    let storeys = site
        .plan_with_version(seed, version)
        .resolved_storeys
        .unwrap();
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tlevel\tx\ty\tto_x\tto_y\tlabel\tindex\tanchor_x\tanchor_y\tvalue"
    )?;
    let mut row = |record: &str,
                   z: i8,
                   p: Point,
                   to: Option<Point>,
                   label: &str,
                   index: Option<u8>,
                   anchor: Option<Point>,
                   value: &str| {
        let index = index.map(|i| i.to_string()).unwrap_or_default();
        writeln!(
            out,
            "{record}\t{z}\t{}\t{}\t{}\t{label}\t{index}\t{}\t{value}",
            p.x,
            p.y,
            coordinate(to),
            coordinate(anchor)
        )
    };
    row(
        "site",
        0,
        site.entrance,
        Some(site.inward),
        "HallHotel",
        None,
        None,
        &format!("{program:?}"),
    )?;
    for (inside, outside) in site.exterior_doors(seed) {
        row(
            "entrance",
            0,
            inside,
            Some(outside),
            "Hall",
            None,
            Some(inside),
            "",
        )?;
    }
    for floor in &storeys.floors {
        let z = floor.level;
        for cell in &floor.cells {
            let (name, index) = site
                .space_at(seed, cell.point, z)
                .map(role)
                .unwrap_or(("Opening", None));
            row("cell", z, cell.point, None, name, index, None, "")?;
        }
        for edge in &floor.edges {
            let (label, anchor) = match edge.kind {
                FloorEdgeKind::Wall => ("Wall", None),
                FloorEdgeKind::Window => ("Window", None),
                FloorEdgeKind::Door { anchor } => ("Door", Some(anchor)),
            };
            let latch = anchor
                .and_then(|point| site.private_latch(seed, StoreyPosition { point, level: z }))
                .map_or("", |(_, locked)| if locked { "locked" } else { "unlocked" });
            row("edge", z, edge.a, Some(edge.b), label, None, anchor, latch)?;
        }
        for slot in &floor.props {
            let (x, y) = [(0, -1), (1, 0), (0, 1), (-1, 0)][slot.facing as usize];
            let toward = Some(Point::new(slot.point.x + x, slot.point.y + y));
            row(
                "prop",
                z,
                slot.point,
                toward,
                &format!("{:?}", slot.role),
                None,
                None,
                &slot.facing.to_string(),
            )?;
            if z == 0
                && let Some(station) = site.kitchen_station(slot.point)
            {
                row(
                    "station",
                    z,
                    slot.point,
                    toward,
                    &format!("{station:?}"),
                    None,
                    None,
                    "",
                )?;
            }
        }
        for g in site.guest_rooms(seed, z) {
            let style = g.furnishing.to_string();
            for (label, a, b) in [
                ("Guest", g.entrance, g.outside),
                ("Bath", g.bath_door, g.bath_approach),
            ] {
                row(
                    "threshold",
                    z,
                    a,
                    Some(b),
                    label,
                    Some(g.index),
                    Some(a),
                    &style,
                )?;
            }
        }
    }
    for (i, s) in storeys.stairs.iter().enumerate() {
        row(
            "stair",
            s.lower.level,
            s.lower.point,
            Some(s.upper.point),
            "Flight",
            Some(i as u8),
            None,
            &s.upper.level.to_string(),
        )?;
        for (sequence, point) in s.treads.iter().enumerate() {
            row(
                "tread",
                s.lower.level,
                *point,
                None,
                "Tread",
                Some(i as u8),
                None,
                &sequence.to_string(),
            )?;
        }
    }
    out.flush()?;
    Ok(())
}
