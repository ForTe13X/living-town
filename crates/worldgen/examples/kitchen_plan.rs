//! Export signed domestic kitchen zones, additions, and walks.
use std::{
    collections::BTreeSet,
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    BuildingPlan, Point, PropRole,
    furnishing::kitchen::KitchenRun,
    regional::{DOMESTIC_KITCHEN_PROGRAM_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
    windows::{compact_window_bay, upper_window_face},
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn export(
    out: &mut impl Write,
    seed: u64,
    building: &BuildingPlan,
    floor: &FloorPlan,
    run: &KitchenRun,
) -> io::Result<()> {
    let Some(program) = &run.program else {
        return Ok(());
    };
    let mut row = |record: &str, label: &str, at: Point, to: Point, value: &str| {
        writeln!(
            out,
            "{record}\t{seed}\t{}\t{}\t{}\t{}\t{}\t{label}\t{}\t{}\t{}\t{}\t{value}",
            building.id.x,
            building.id.y,
            floor.level,
            run.room.x,
            run.room.y,
            at.x,
            at.y,
            to.x,
            to.y
        )
    };
    row(
        "room",
        &format!("{:?}", program.layout),
        run.room,
        run.room,
        &format!("{:?}", program.tier),
    )?;
    row(
        "size",
        &format!("{:?}", program.size),
        run.room,
        run.room,
        &format!(
            "{};{};{:?}",
            program.area, program.clear_area, building.kind
        ),
    )?;
    row(
        "entry",
        "Entry",
        program.threshold_from,
        program.threshold,
        "",
    )?;
    let cells: BTreeSet<_> = program
        .zones
        .iter()
        .flat_map(|zone| zone.cells.iter().copied())
        .collect();
    for zone in &program.zones {
        let label = format!("{:?}", zone.kind);
        for &p in &zone.cells {
            row("zone", &label, p, p, "")?;
        }
    }
    for &p in &cells {
        for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
            let q = Point::new(p.x + dx, p.y + dy);
            let edge = floor.edge_between(p, q).map(|edge| edge.kind);
            if cells.contains(&q) && (p >= q || edge.is_none()) {
                continue;
            }
            let window = upper_window_face(building, floor.level, p, (dx, dy)).map_or_else(
                || {
                    floor.cell(q) == Some(Cell::Wall)
                        && floor.cell(Point::new(q.x + dx, q.y + dy)).is_none()
                        && (building.domestic_window_side(seed, floor, q) == Some((dx, dy))
                            || compact_window_bay(floor, q, side).is_some())
                },
                |bay| bay.is_some(),
            );
            let label = match edge {
                Some(Edge::Door { .. }) => "Door",
                Some(Edge::Window) => "Window",
                _ if window => "Window",
                Some(Edge::Wall) => "Wall",
                None if floor.cell(q) == Some(Cell::Door) => "Door",
                None if floor.cell(q).is_none_or(|cell| !cell.walkable()) => "Wall",
                None => "Open",
            };
            row("edge", label, p, q, "")?;
        }
    }
    if let Some(join) = program.join {
        row("join", "Worktop join", join, program.extra[0].point, "")?;
    }
    let sink = run
        .modules
        .iter()
        .take(run.modules.len() - program.extra.len())
        .find(|m| m.role == PropRole::Counter)
        .map(|m| m.point);
    for slot in floor
        .props
        .iter()
        .filter(|slot| cells.contains(&slot.point))
    {
        let added = program
            .extra
            .iter()
            .any(|module| module.point == slot.point);
        let label = match slot.role {
            PropRole::Counter if sink == Some(slot.point) => "Sink",
            PropRole::Counter => "Prep",
            PropRole::Shelf => "Pantry",
            PropRole::Table => "Table",
            PropRole::Chair => "Chair",
            _ => "Fixture",
        };
        row(
            if added { "addition" } else { "fixture" },
            label,
            slot.point,
            slot.point,
            &slot.facing.to_string(),
        )?;
    }
    for contact in &program.contacts {
        row(
            "contact",
            "Working side",
            contact.module.approach,
            contact.module.point,
            "",
        )?;
        for pair in contact.route.windows(2) {
            row("walk", "Route", pair[0], pair[1], "")?;
        }
    }
    for accent in &program.accents {
        row(
            "accent",
            &format!("{:?}", accent.kind),
            accent.inside,
            accent.wall,
            &accent.height_mm.to_string(),
        )?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args
        .next()
        .ok_or("usage: kitchen_plan SEED X Y [X Y ...]")?
        .parse()?;
    let world = RegionalWorld::with_version(seed, VERSION).ok_or("missing region")?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tbuilding_x\tbuilding_y\tlevel\tanchor_x\tanchor_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    while let Some(x) = args.next() {
        let entrance = Point::new(x.parse()?, args.next().ok_or("missing Y")?.parse()?);
        if !entrance.in_bounds() {
            return Err("entrance is outside the supported world".into());
        }
        let building = world
            .buildings_in_chunk(entrance.chunk())
            .into_iter()
            .find(|building| building.id == entrance)
            .ok_or("no building at entrance")?;
        if let Some(stack) = &building.resolved_storeys {
            for floor in &stack.floors {
                for run in building.kitchen_runs(floor.level) {
                    export(&mut out, seed, &building, floor, run)?;
                }
            }
        }
    }
    out.flush()?;
    Ok(())
}
