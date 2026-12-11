//! Export a selected generated ward's doors, fixture footprints and working positions.
use std::{
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    Point, PropRole,
    regional::{RegionalWorld, WARD_OBSERVATION_REGION_GENERATOR_VERSION},
    storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition},
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args
        .next()
        .ok_or("usage: ward_observation_plan SEED BUILDING_X BUILDING_Y LEVEL DOOR_X DOOR_Y")?
        .parse()?;
    let mut number = || -> Result<i32, Box<dyn Error>> {
        Ok(args.next().ok_or("missing coordinate or level")?.parse()?)
    };
    let id = Point::new(number()?, number()?);
    let doorway = StoreyPosition {
        level: number()?.try_into()?,
        point: Point::new(number()?, number()?),
    };
    let world = RegionalWorld::with_version(seed, WARD_OBSERVATION_REGION_GENERATOR_VERSION)
        .ok_or("missing region")?;
    let building = world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|p| p.id == id)
        .ok_or("missing hospital")?;
    let floor = building
        .resolved_storeys
        .as_ref()
        .and_then(|s| s.floor(doorway.level))
        .ok_or("missing hospital floor")?;
    let ward = world
        .ward_observations(id)
        .iter()
        .find(|ward| ward.doorway == doorway)
        .ok_or("no fitted ward at the doorway")?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tbuilding_x\tbuilding_y\tlevel\tdoor_x\tdoor_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    let mut row = |record: &str, label: &str, a: Point, b: Point, value: &str| {
        writeln!(
            out,
            "{record}\t{seed}\t{}\t{}\t{}\t{}\t{}\t{label}\t{}\t{}\t{}\t{}\t{value}",
            id.x, id.y, doorway.level, doorway.point.x, doorway.point.y, a.x, a.y, b.x, b.y
        )
    };
    row(
        "ward",
        &format!("{:?}", ward.layout),
        doorway.point,
        ward.inside,
        "",
    )?;
    let cadence = worldgen::windows::window_cadence(seed, id);
    for (p, zone) in ward.zones() {
        row("zone", &format!("{zone:?}"), p, p, "")?;
        for (dx, dy) in SIDES {
            let q = Point::new(p.x + dx, p.y + dy);
            let outside = Point::new(q.x + dx, q.y + dy);
            let along = if dx == 0 {
                q.x - building.door.x
            } else {
                q.y - building.door.y
            };
            let edge = floor.edge_between(p, q);
            if ward.zone_at(q).is_some() && (p >= q || edge.is_none()) {
                continue;
            }
            let label = match edge.map(|edge| edge.kind) {
                Some(FloorEdgeKind::Door { .. }) => "Door",
                Some(FloorEdgeKind::Wall) => "Wall",
                Some(FloorEdgeKind::Window) => "Window",
                None => match floor.cell(q) {
                    Some(FloorCellKind::Door) => "Door",
                    Some(FloorCellKind::Wall)
                        if floor.cell(outside).is_none() && along.rem_euclid(cadence) == 0 =>
                    {
                        "Window"
                    }
                    Some(FloorCellKind::Wall) | None => "Wall",
                    _ => "Open",
                },
            };
            row("edge", label, p, q, "")?;
        }
    }
    for (i, bed) in ward.beds.iter().enumerate() {
        let label = (i + 1).to_string();
        row("bed", &label, bed.head.point, bed.foot, "")?;
        for &at in &bed.contacts {
            row("bedside", &label, at, bed.head.point, "")?;
        }
        if let Some(headwall) = bed.headwall {
            row(
                "headwall",
                &label,
                headwall.bay,
                headwall.wall,
                &headwall.height_mm.to_string(),
            )?;
        }
    }
    for bin in &ward.supplies {
        row("fixture", "Supply", bin.slot.point, bin.stand, "")?;
        for pair in bin.route.windows(2) {
            row("route", "Supply", pair[0], pair[1], "")?;
        }
    }
    if let Some(station) = &ward.station {
        row(
            "fixture",
            "Observation",
            station.slot.point,
            station.stand,
            if station.reused {
                "Existing table"
            } else {
                "New stand"
            },
        )?;
        for pair in station.route.windows(2) {
            row("route", "Observation", pair[0], pair[1], "")?;
        }
    }
    for slot in floor
        .props
        .iter()
        .filter(|slot| ward.zone_at(slot.point).is_some())
    {
        if ward
            .station
            .as_ref()
            .is_some_and(|station| station.slot.point == slot.point)
        {
            continue;
        }
        let label = match slot.role {
            PropRole::Table => "Table",
            PropRole::Chair => "Stool",
            _ => continue,
        };
        row(
            "furniture",
            label,
            slot.point,
            slot.point,
            &slot.facing.to_string(),
        )?;
    }
    Ok(())
}
