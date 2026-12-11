//! Compare a generated private bedroom immediately before and after subdivision.
use std::{
    collections::BTreeSet,
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    BuildingPlan, Point, RoomKind,
    furnishing::{
        domestic::{BedroomContactKind, DomesticBedroomPlan, DomesticRoom},
        stock_surface,
    },
    regional::{
        DOMESTIC_BEDROOM_PROGRAM_REGION_GENERATOR_VERSION as BEFORE,
        RESIDENTIAL_SUITE_SUBDIVISION_REGION_GENERATOR_VERSION as AFTER, RegionalWorld,
    },
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
    windows::{compact_window_bay, upper_window_face},
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const USAGE: &str =
    "usage: residential_subdivision_plan SEED BUILDING_X BUILDING_Y LEVEL [ANCHOR_X ANCHOR_Y]";

struct Query {
    seed: u64,
    building: Point,
    level: i8,
    anchor: Option<Point>,
}

impl Query {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Option<Self>, Box<dyn Error>> {
        let first = args.next().ok_or(USAGE)?;
        if first == "--help" || first == "-h" {
            println!("{USAGE}");
            return Ok(None);
        }
        let seed = first.parse()?;
        let building = Point::new(
            args.next().ok_or(USAGE)?.parse()?,
            args.next().ok_or(USAGE)?.parse()?,
        );
        let level = args.next().ok_or(USAGE)?.parse()?;
        let anchor = match args.next() {
            Some(x) => Some(Point::new(x.parse()?, args.next().ok_or(USAGE)?.parse()?)),
            None => None,
        };
        if args.next().is_some() || !building.in_bounds() || anchor.is_some_and(|p| !p.in_bounds())
        {
            return Err(USAGE.into());
        }
        Ok(Some(Self {
            seed,
            building,
            level,
            anchor,
        }))
    }

    fn select(
        &self,
        version: u32,
        anchor: Option<Point>,
        out: &mut impl Write,
    ) -> Result<Point, Box<dyn Error>> {
        let world = RegionalWorld::with_version(self.seed, version).ok_or("missing region")?;
        let building = world
            .buildings_in_chunk(self.building.chunk())
            .into_iter()
            .find(|p| p.id == self.building)
            .ok_or("missing building")?;
        let floor = building
            .resolved_storeys
            .as_ref()
            .and_then(|stack| stack.floors.iter().find(|floor| floor.level == self.level))
            .ok_or("missing storey")?;
        let (room, program) = building
            .domestic_rooms(self.level)
            .iter()
            .filter(|room| anchor.is_none_or(|p| p == room.anchor))
            .filter_map(|room| room.bedroom.as_ref().map(|program| (room, program)))
            .max_by_key(|(room, program)| (program.area, room.anchor))
            .ok_or("missing bedroom at the selected address")?;
        export(out, self.seed, version, &building, floor, room, program)?;
        Ok(room.anchor)
    }
}

fn edge_label(
    building: &BuildingPlan,
    floor: &FloorPlan,
    seed: u64,
    p: Point,
    side: usize,
) -> &'static str {
    let (dx, dy) = SIDES[side];
    let q = Point::new(p.x + dx, p.y + dy);
    let explicit = floor.edge_between(p, q).map(|edge| edge.kind);
    let window = upper_window_face(building, floor.level, p, (dx, dy)).map_or_else(
        || {
            floor.cell(q) == Some(Cell::Wall)
                && floor.cell(Point::new(q.x + dx, q.y + dy)).is_none()
                && (building.domestic_window_side(seed, floor, q) == Some((dx, dy))
                    || compact_window_bay(floor, q, side).is_some())
        },
        |bay| bay.is_some(),
    );
    match explicit {
        Some(Edge::Door { .. }) => "Door",
        Some(Edge::Window) => "Window",
        _ if window => "Window",
        Some(Edge::Wall) => "Wall",
        None if floor.cell(q) == Some(Cell::Door) => "Door",
        None if floor.cell(q).is_none_or(|cell| !cell.walkable()) => "Wall",
        None => "Open",
    }
}

fn export(
    out: &mut impl Write,
    seed: u64,
    version: u32,
    building: &BuildingPlan,
    floor: &FloorPlan,
    room: &DomesticRoom,
    program: &DomesticBedroomPlan,
) -> io::Result<()> {
    let anchor = room.anchor;
    let mut row = |record: &str, label: &str, at: Point, to: Point, value: &str| {
        writeln!(
            out,
            "{record}\t{seed}\t{version}\t{}\t{}\t{}\t{}\t{}\t{label}\t{}\t{}\t{}\t{}\t{value}",
            building.id.x, building.id.y, floor.level, anchor.x, anchor.y, at.x, at.y, to.x, to.y
        )
    };
    row(
        "suite",
        &format!("{:?}", building.kind),
        anchor,
        anchor,
        &format!(
            "{};{};{:?};{:?};{:?}",
            program.area, program.clear_area, program.size, program.layout, program.tier
        ),
    )?;
    row(
        "entry",
        "Private threshold",
        program.threshold.outside,
        program.threshold.inside,
        "",
    )?;
    let cells: BTreeSet<_> = program
        .zones
        .iter()
        .flat_map(|zone| zone.cells.iter().copied())
        .collect();
    if let Some(subdivision) = &program.subdivision {
        for subroom in &subdivision.rooms {
            for &p in &subroom.cells {
                row("subroom", &format!("{:?}", subroom.kind), p, p, "")?;
            }
        }
        for edge in &subdivision.partitions {
            let label = match edge.kind {
                Edge::Wall => "Wall",
                Edge::Door { .. } => "Door",
                Edge::Window => "Window",
            };
            row("partition", label, edge.a, edge.b, "")?;
        }
        for door in &subdivision.doors {
            row(
                "suite_door",
                "Inward swing",
                door.from,
                door.to,
                &format!("{};{}", door.anchor.x, door.anchor.y),
            )?;
        }
    }
    for zone in &program.zones {
        for &p in &zone.cells {
            row("cell", &format!("{:?}", zone.kind), p, p, "")?;
        }
    }
    for &p in &cells {
        for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
            let q = Point::new(p.x + dx, p.y + dy);
            if cells.contains(&q) && (p >= q || floor.edge_between(p, q).is_none()) {
                continue;
            }
            let label = edge_label(building, floor, seed, p, side);
            if label != "Open" {
                row("edge", label, p, q, "")?;
            }
        }
    }
    let mut occupied = BTreeSet::new();
    for (index, support) in program.storage.iter().enumerate() {
        let slot = support.slot;
        occupied.insert(slot.point);
        row(
            "storage",
            if index == 0 {
                "Wardrobe"
            } else {
                "Hanging bay"
            },
            slot.point,
            support.stand,
            &format!("{};{}", slot.facing, support.reused),
        )?;
    }
    for fixture in room
        .fixtures
        .iter()
        .filter(|fixture| fixture.mount_height_dm.is_none())
    {
        for &p in &fixture.footprint {
            if !occupied.contains(&p) {
                row(
                    "fixture",
                    &format!("{:?}", fixture.role),
                    p,
                    fixture.point,
                    &fixture.facing.to_string(),
                )?;
            }
        }
        occupied.extend(fixture.footprint.iter().copied());
    }
    for slot in floor
        .props
        .iter()
        .filter(|slot| cells.contains(&slot.point) && !occupied.contains(&slot.point))
    {
        row(
            "fixture",
            &format!("{:?}", slot.role),
            slot.point,
            slot.point,
            &slot.facing.to_string(),
        )?;
    }
    for (index, contact) in program.contacts.iter().enumerate() {
        let label = format!("{:?}", contact.kind);
        let index = index.to_string();
        row("contact", &label, contact.stand, contact.fixture, &index)?;
        for step in contact.route.windows(2) {
            row("walk", &label, step[0], step[1], &index)?;
        }
        if contact.kind == BedroomContactKind::Storage
            && let Some(surface) = floor
                .props
                .iter()
                .find(|slot| slot.point == contact.fixture)
                .and_then(|slot| stock_surface(RoomKind::Rest, slot.role))
        {
            row(
                "stock",
                &format!("{surface:?}"),
                contact.fixture,
                contact.stand,
                &index,
            )?;
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let Some(query) = Query::parse(std::env::args().skip(1))? else {
        return Ok(());
    };
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tversion\tbuilding_x\tbuilding_y\tlevel\tanchor_x\tanchor_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    let anchor = query.select(BEFORE, query.anchor, &mut out)?;
    query.select(AFTER, Some(anchor), &mut out)?;
    out.flush()?;
    Ok(())
}
