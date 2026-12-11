//! Export the existing doors and paths through an ordinary generated retail reserve.
use std::{
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    Point,
    regional::{RETAIL_RESERVE_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::{FloorCellKind, FloorEdgeKind},
};

const CARDINAL: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args
        .next()
        .ok_or("usage: retail_reserve_plan SEED X Y")?
        .parse()?;
    let id = Point::new(
        args.next().ok_or("missing X")?.parse()?,
        args.next().ok_or("missing Y")?.parse()?,
    );
    let world = RegionalWorld::with_version(seed, RETAIL_RESERVE_REGION_GENERATOR_VERSION)
        .ok_or("missing region")?;
    let plan = world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|plan| plan.id == id)
        .ok_or("no generated building at entrance")?;
    let grade = plan
        .resolved_storeys
        .as_ref()
        .and_then(|stack| stack.floor(0))
        .ok_or("missing retail grade")?;
    let fit = world
        .retail_reserve(&plan, grade)
        .ok_or("no fitted retail reserve")?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tbuilding_x\tbuilding_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    let mut row = |record: &str, label: &str, a: Point, b: Point, value: &str| {
        writeln!(
            out,
            "{record}\t{seed}\t{}\t{}\t{label}\t{}\t{}\t{}\t{}\t{value}",
            id.x, id.y, a.x, a.y, b.x, b.y
        )
    };
    row(
        "room",
        &format!("{:?}", fit.layout),
        id,
        id,
        &format!("{:?}", fit.kind),
    )?;
    for (point, zone) in fit.zones() {
        row("zone", &format!("{zone:?}"), point, point, "")?;
        for (dx, dy) in CARDINAL {
            let other = Point::new(point.x + dx, point.y + dy);
            let edge = grade.edge_between(point, other);
            if fit.zone_at(other).is_some() && (point >= other || edge.is_none()) {
                continue;
            }
            let label = match edge.map(|edge| edge.kind) {
                Some(FloorEdgeKind::Wall) => "Wall",
                Some(FloorEdgeKind::Window) => "Window",
                Some(FloorEdgeKind::Door { .. }) => "Door",
                None => match grade.cell(other) {
                    Some(FloorCellKind::Door) => "Door",
                    Some(FloorCellKind::Wall) | None => "Wall",
                    _ => "Open",
                },
            };
            row("edge", label, point, other, "")?;
        }
    }
    for rack in &fit.racks {
        let joins = rack.joins.map(u8::from);
        row(
            "rack",
            "Shelf",
            rack.slot.point,
            rack.stand,
            &format!("{}{}", joins[0], joins[1]),
        )?;
    }
    for (name, access) in std::iter::once(("Sales", &fit.sales))
        .chain(fit.receiving.as_ref().map(|a| ("Receiving", a)))
    {
        row("entry", name, access.door, access.inside, "")?;
        for edge in access.route.windows(2) {
            row("route", name, edge[0], edge[1], "")?;
        }
    }
    Ok(())
}
