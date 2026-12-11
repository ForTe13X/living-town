//! Export fitted domestic baths without replaying their geometry or layout rules.
use std::{
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    BuildingPlan, Point,
    furnishing::domestic::BathDecorationSupport,
    regional::{DOMESTIC_BATH_PROGRAM_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn export(
    out: &mut impl Write,
    seed: u64,
    plan: &BuildingPlan,
    floor: &FloorPlan,
) -> io::Result<usize> {
    let mut count = 0;
    for room in plan.domestic_rooms(floor.level) {
        let Some(bath) = &room.bath else { continue };
        let cells = floor.room_region(room.anchor, |_| true);
        let mut row = |record: &str, label: &str, a: Point, b: Point, value: &str| {
            writeln!(
                out,
                "{record}\t{seed}\t{}\t{}\t{}\t{}\t{}\t{label}\t{}\t{}\t{}\t{}\t{value}",
                plan.id.x, plan.id.y, floor.level, room.anchor.x, room.anchor.y, a.x, a.y, b.x, b.y
            )
        };
        row(
            "room",
            &format!("{:?}", room.variant),
            room.anchor,
            bath.threshold.door,
            &format!("{:?}", bath.tier),
        )?;
        for &point in &cells {
            row("cell", "", point, point, "")?;
            for (dx, dy) in SIDES {
                let other = Point::new(point.x + dx, point.y + dy);
                let edge = floor.edge_between(point, other);
                if cells.contains(&other) && (point >= other || edge.is_none()) {
                    continue;
                }
                let label = match edge.map(|edge| edge.kind) {
                    Some(FloorEdgeKind::Door { .. }) => "Door",
                    Some(FloorEdgeKind::Wall) => "Wall",
                    Some(FloorEdgeKind::Window) => "Window",
                    None => match floor.cell(other) {
                        Some(FloorCellKind::Door) => "Door",
                        Some(FloorCellKind::Wall) | None => "Wall",
                        _ => "Open",
                    },
                };
                row("edge", label, point, other, "")?;
            }
        }
        row(
            "entry",
            "Door",
            bath.threshold.outside,
            bath.threshold.inside,
            "",
        )?;
        for zone in &bath.zones {
            let label = format!("{:?}", zone.kind);
            for &point in &zone.cells {
                row("zone", &label, point, point, "")?;
            }
        }
        for fixture in &room.fixtures {
            let label = format!("{:?}", fixture.role);
            for &point in &fixture.footprint {
                row(
                    "fixture",
                    &label,
                    point,
                    fixture.point,
                    &fixture.facing.to_string(),
                )?;
            }
            if let Some([a, b]) = fixture.screen_edge {
                row("screen", &label, a, b, "")?;
            }
        }
        for walk in &bath.routes {
            let label = format!("{:?}", walk.role);
            if let Some(&end) = walk.cells.last() {
                row("contact", &label, end, walk.fixture, "")?;
            }
            for pair in walk.cells.windows(2) {
                row("walk", &label, pair[0], pair[1], "")?;
            }
        }
        for wall in &bath.service_walls {
            let (dx, dy) = SIDES[usize::from((wall.facing + 2) % 4)];
            for &bay in &wall.bays {
                row(
                    "service",
                    "Fixture backing",
                    bay,
                    Point::new(bay.x + dx, bay.y + dy),
                    "",
                )?;
            }
        }
        for detail in &bath.decorations {
            let label = format!("{:?}", detail.kind);
            match detail.support {
                BathDecorationSupport::VanityRim { anchor, facing, .. } => {
                    row("decor", &label, anchor, anchor, &facing.to_string())?;
                }
                BathDecorationSupport::Wall { bay, facing, .. } => {
                    let (dx, dy) = SIDES[usize::from((facing + 2) % 4)];
                    row(
                        "decor",
                        &label,
                        bay,
                        Point::new(bay.x + dx, bay.y + dy),
                        &facing.to_string(),
                    )?;
                }
            }
        }
        count += 1;
    }
    Ok(count)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args
        .next()
        .ok_or("usage: domestic_bath_plan SEED X Y")?
        .parse()?;
    let id = Point::new(
        args.next().ok_or("missing X")?.parse()?,
        args.next().ok_or("missing Y")?.parse()?,
    );
    let world = RegionalWorld::with_version(seed, DOMESTIC_BATH_PROGRAM_REGION_GENERATOR_VERSION)
        .ok_or("missing region")?;
    let plan = world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|plan| plan.id == id)
        .ok_or("no generated building at entrance")?;
    let stack = plan
        .resolved_storeys
        .as_ref()
        .ok_or("building lacks resolved floor plans")?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tbuilding_x\tbuilding_y\tlevel\tanchor_x\tanchor_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    let mut count = 0;
    for floor in &stack.floors {
        count += export(&mut out, seed, &plan, floor)?;
    }
    if count == 0 {
        return Err("building lacks fitted baths".into());
    }
    Ok(())
}
