//! Export generated household layouts with their signed and measured fittings.
use std::{
    collections::BTreeSet,
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    BuildingPlan, ChunkCoord, Point,
    furnishing::{
        activity::{self, ActivityKind, ActivityRole},
        living::{self, LivingDecorMount, LivingRoomPlan},
        seating::seating_groups,
    },
    regional::{DOMESTIC_LIVING_PROGRAM_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn export(
    out: &mut impl Write,
    seed: u64,
    building: &BuildingPlan,
    floor: &FloorPlan,
    room: &LivingRoomPlan,
) -> io::Result<()> {
    let mut row = |record: &str, label: &str, a: Point, b: Point, value: &str| {
        writeln!(
            out,
            "{record}\t{seed}\t{}\t{}\t{}\t{}\t{}\t{label}\t{}\t{}\t{}\t{}\t{value}",
            building.id.x,
            building.id.y,
            floor.level,
            room.anchor.x,
            room.anchor.y,
            a.x,
            a.y,
            b.x,
            b.y,
        )
    };
    let cells: BTreeSet<_> = room
        .zones
        .iter()
        .flat_map(|zone| zone.cells.iter().copied())
        .collect();
    row(
        "room",
        &format!("{:?}", room.layout),
        room.anchor,
        room.entrance.point,
        &format!("{:?}", room.tier),
    )?;
    row(
        "size",
        &format!("{:?}", room.size),
        room.anchor,
        room.anchor,
        &format!("{};{};{:?}", room.area, room.clear_area, building.kind),
    )?;
    row("entry", "Entrance", room.threshold_from, room.threshold, "")?;
    for zone in &room.zones {
        let name = format!("{:?}", zone.kind);
        for &point in &zone.cells {
            row("zone", &name, point, point, "")?;
        }
    }
    for &point in &cells {
        for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
            let other = Point::new(point.x + dx, point.y + dy);
            let edge = floor.edge_between(point, other);
            if cells.contains(&other) && (point >= other || edge.is_none()) {
                continue;
            }
            let window =
                worldgen::windows::upper_window_face(building, floor.level, point, (dx, dy))
                    .map_or_else(
                        || {
                            floor.cell(other) == Some(FloorCellKind::Wall)
                                && floor.cell(Point::new(other.x + dx, other.y + dy)).is_none()
                                && (building.domestic_window_side(seed, floor, other)
                                    == Some((dx, dy))
                                    || worldgen::windows::compact_window_bay(floor, other, side)
                                        .is_some())
                        },
                        |bay| bay.is_some(),
                    );
            let name = match edge.map(|e| e.kind) {
                Some(FloorEdgeKind::Door { .. }) => "Door",
                Some(FloorEdgeKind::Window) => "Window",
                _ if window => "Window",
                Some(FloorEdgeKind::Wall) => "Wall",
                None if floor.cell(other) == Some(FloorCellKind::Door) => "Door",
                None if floor.cell(other).is_none_or(|cell| !cell.walkable()) => "Wall",
                _ => "Open",
            };
            row("edge", name, point, other, "")?;
        }
    }
    let seating = seating_groups(seed, VERSION, building, floor);
    for slot in floor
        .props
        .iter()
        .filter(|slot| cells.contains(&slot.point))
    {
        let point = slot.point;
        let dining = activity::activity_groups(building, floor.level)
            .filter(|group| group.kind == ActivityKind::Dining)
            .flat_map(|group| &group.fixtures)
            .find(|fixture| fixture.point == point)
            .map(|fixture| match fixture.role {
                ActivityRole::DiningTable => "Dining table",
                ActivityRole::DiningChair => "Dining seat",
                _ => "Activity",
            });
        let label = dining
            .or_else(|| {
                seating.iter().find_map(|group| {
                    if group.seats.contains(&point) {
                        Some("Seat")
                    } else if group.side_table == Some(point) {
                        Some("Cabinet")
                    } else if group.coffee_table.is_some_and(|slot| slot.point == point) {
                        Some("Coffee table")
                    } else if group.television.is_some_and(|tv| tv.point == point) {
                        Some("TV")
                    } else {
                        None
                    }
                })
            })
            .map_or_else(|| format!("{:?}", slot.role), str::to_owned);
        row("fixture", &label, point, point, &slot.facing.to_string())?;
    }
    for contact in &room.contacts {
        row(
            "contact",
            "Working side",
            contact.stand,
            contact.fixture.point,
            "",
        )?;
        for pair in contact.route.windows(2) {
            row("walk", "Access", pair[0], pair[1], "")?;
        }
    }
    for decor in &room.decorations {
        let label = format!("{:?}", decor.kind);
        match decor.mount {
            LivingDecorMount::Wall {
                inside,
                wall,
                facing,
                height_mm,
            } => row(
                "wall_decor",
                &label,
                inside,
                wall,
                &format!("{facing};{height_mm}"),
            )?,
            LivingDecorMount::Surface {
                support,
                offset_mm: [x, z],
            } => row(
                "top_decor",
                &label,
                support.point,
                support.point,
                &format!("{};{x};{z}", support.facing),
            )?,
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args
        .next()
        .ok_or("usage: living_room_plan SEED X Y [RADIUS_CHUNKS]")?
        .parse()?;
    let entrance = Point::new(
        args.next().ok_or("missing X")?.parse()?,
        args.next().ok_or("missing Y")?.parse()?,
    );
    let radius = args.next().map_or(Ok(0), |x| x.parse::<i32>())?;
    if !entrance.in_bounds() {
        return Err("entrance is outside the supported world".into());
    }
    if !(0..=20).contains(&radius) || args.next().is_some() {
        return Err("expected one optional window radius from 0 to 20 chunks".into());
    }
    let world = RegionalWorld::with_version(seed, VERSION).ok_or("missing region")?;
    let center = entrance.chunk();
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tbuilding_x\tbuilding_y\tlevel\tanchor_x\tanchor_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    let mut seen = BTreeSet::new();
    for y in center.y - radius..=center.y + radius {
        for x in center.x - radius..=center.x + radius {
            for building in world.buildings_in_chunk(ChunkCoord { x, y }) {
                if (radius == 0 && building.id != entrance) || !seen.insert(building.id) {
                    continue;
                }
                if let Some(stack) = &building.resolved_storeys {
                    for floor in &stack.floors {
                        for room in living::fit(seed, VERSION, &building, floor) {
                            export(&mut out, seed, &building, floor, &room)?;
                        }
                    }
                }
            }
        }
    }
    out.flush()?;
    Ok(())
}
