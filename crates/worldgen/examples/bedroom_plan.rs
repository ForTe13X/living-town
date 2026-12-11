//! Export measured v132 private bedrooms, or list ordinary candidate witnesses.
use std::{
    collections::BTreeSet,
    error::Error,
    io::{self, BufWriter, Write},
};

use worldgen::{
    BuildingPlan, ChunkCoord, Point, RoomKind,
    furnishing::{
        domestic::{BedroomDecorMount, DomesticBedroomPlan, DomesticRoom},
        stock_surface,
    },
    regional::{DOMESTIC_BEDROOM_PROGRAM_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
    windows::{compact_window_bay, upper_window_face},
};

const USAGE: &str =
    "usage: bedroom_plan SEED [X Y] [--level L] [--radius R] [--scan N] [--candidates]";
const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

struct Query {
    seed: u64,
    address: Option<Point>,
    level: Option<i8>,
    radius: i32,
    sample: usize,
    candidates: bool,
}

impl Query {
    fn new(mut args: impl Iterator<Item = String>) -> Result<Option<Self>, Box<dyn Error>> {
        let first = args.next().ok_or(USAGE)?;
        if first == "--help" || first == "-h" {
            println!("{USAGE}");
            return Ok(None);
        }
        let mut query = Self {
            seed: first.parse()?,
            address: None,
            level: None,
            radius: 0,
            sample: 48,
            candidates: false,
        };
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--level" => query.level = Some(args.next().ok_or("missing level")?.parse()?),
                "--radius" => query.radius = args.next().ok_or("missing radius")?.parse()?,
                "--scan" => query.sample = args.next().ok_or("missing scan size")?.parse()?,
                "--candidates" => query.candidates = true,
                _ if query.address.is_none() => {
                    query.address = Some(Point::new(
                        arg.parse()?,
                        args.next().ok_or("missing building Y")?.parse()?,
                    ));
                }
                _ => return Err(USAGE.into()),
            }
        }
        if !(0..=12).contains(&query.radius)
            || !(1..=384).contains(&query.sample)
            || query.address.is_some_and(|p| !p.in_bounds())
            || (query.address.is_none() && query.radius != 0)
        {
            return Err("choose a valid address, radius 0–12 and scan size 1–384".into());
        }
        Ok(Some(query))
    }

    fn addresses(&self, world: &RegionalWorld) -> BTreeSet<Point> {
        if let Some(address) = self.address {
            if self.radius == 0 {
                return [address].into_iter().collect();
            }
            let center = address.chunk();
            let mut found = BTreeSet::new();
            for y in center.y - self.radius..=center.y + self.radius {
                for x in center.x - self.radius..=center.x + self.radius {
                    found.extend(
                        world
                            .buildings_in_chunk(ChunkCoord { x, y })
                            .into_iter()
                            .map(|b| b.id),
                    );
                }
            }
            return found;
        }
        let count = self.sample;
        world
            .fringe_sites()
            .iter()
            .take(count)
            .map(|site| site.id)
            .chain(
                world
                    .urban_districts()
                    .iter()
                    .flat_map(|site| &site.parcels)
                    .take(count)
                    .map(|parcel| parcel.id),
            )
            .chain(
                world
                    .settlement_tracts()
                    .iter()
                    .flat_map(|tract| &tract.parcels)
                    .take(count)
                    .map(|parcel| parcel.id),
            )
            .chain(
                world
                    .highstreet_compounds()
                    .chain(world.tract_compounds())
                    .take(count)
                    .flat_map(|site| [site.produce.entrance, site.stationery.entrance, site.lobby]),
            )
            .collect()
    }
}

fn export(
    out: &mut impl Write,
    seed: u64,
    building: &BuildingPlan,
    floor: &FloorPlan,
    room: &DomesticRoom,
    program: &DomesticBedroomPlan,
) -> io::Result<()> {
    let anchor = room.anchor;
    let mut row = |record: &str, label: &str, at: Point, to: Point, value: &str| {
        writeln!(
            out,
            "{record}\t{seed}\t{}\t{}\t{}\t{}\t{}\t{label}\t{}\t{}\t{}\t{}\t{value}",
            building.id.x, building.id.y, floor.level, anchor.x, anchor.y, at.x, at.y, to.x, to.y
        )
    };
    row(
        "room",
        &format!("{:?}", program.layout),
        anchor,
        anchor,
        &format!("{:?}", program.tier),
    )?;
    row(
        "size",
        &format!("{:?}", program.size),
        anchor,
        anchor,
        &format!(
            "{};{};{:?}",
            program.area, program.clear_area, building.kind
        ),
    )?;
    row(
        "entry",
        "Threshold",
        program.threshold.outside,
        program.threshold.inside,
        "",
    )?;
    if let Some(unit) = building.dwellings.iter().find(|unit| {
        unit.entrance.level == floor.level && unit.cells.binary_search(&anchor).is_ok()
    }) {
        row("owner", "Private entry", unit.entrance.point, anchor, "")?;
    }
    let cells: BTreeSet<_> = program
        .zones
        .iter()
        .flat_map(|z| z.cells.iter().copied())
        .collect();
    for zone in &program.zones {
        for &p in &zone.cells {
            row("zone", &format!("{:?}", zone.kind), p, p, "")?;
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
    let mut recorded = BTreeSet::new();
    for fixture in &room.fixtures {
        let label = format!("{:?}", fixture.role);
        if let Some(height) = fixture.mount_height_dm {
            let p = fixture.point;
            let (dx, dy) = SIDES[usize::from((fixture.facing + 2) % 4)];
            row(
                "legacy_decor",
                &label,
                p,
                Point::new(p.x + dx, p.y + dy),
                &format!("{};{}", fixture.facing, u16::from(height) * 100),
            )?;
        }
        for &p in &fixture.footprint {
            recorded.insert(p);
            row(
                "fixture",
                &label,
                p,
                fixture.point,
                &fixture.facing.to_string(),
            )?;
        }
    }
    for (i, bed_storage) in program.storage.iter().enumerate() {
        let slot = bed_storage.slot;
        recorded.insert(slot.point);
        row(
            "storage",
            if i == 0 { "Wardrobe" } else { "Hanging bay" },
            slot.point,
            bed_storage.stand,
            &format!("{};{}", slot.facing, bed_storage.reused),
        )?;
        if let Some(surface) = stock_surface(RoomKind::Rest, slot.role) {
            row(
                "stock",
                &format!("{surface:?}"),
                slot.point,
                bed_storage.stand,
                "Personal stock support",
            )?;
        }
    }
    for slot in floor
        .props
        .iter()
        .filter(|s| cells.contains(&s.point) && !recorded.contains(&s.point))
    {
        let p = slot.point;
        row(
            "fixture",
            &format!("{:?}", slot.role),
            p,
            p,
            &slot.facing.to_string(),
        )?;
    }
    for contact in &program.contacts {
        let label = format!("{:?}", contact.kind);
        row(
            "contact",
            &label,
            contact.stand,
            contact.fixture,
            &contact.route.len().saturating_sub(1).to_string(),
        )?;
        for path in contact.route.windows(2) {
            row("walk", &label, path[0], path[1], "")?;
        }
    }
    for decor in &program.decorations {
        let label = format!("{:?}", decor.kind);
        match decor.mount {
            BedroomDecorMount::Wall {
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
            BedroomDecorMount::Surface {
                support,
                offset_mm: [x, z],
                height_mm,
            } => row(
                "top_decor",
                &label,
                support.point,
                support.point,
                &format!("{};{x};{z};{height_mm}", support.facing),
            )?,
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let Some(query) = Query::new(std::env::args().skip(1))? else {
        return Ok(());
    };
    let world = RegionalWorld::with_version(query.seed, VERSION).ok_or("missing region")?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "{}",
        if query.candidates {
            "seed\tbuilding_x\tbuilding_y\tlevel\tanchor_x\tanchor_y\tbuilding\tlayout\tsize\ttier\tarea\tclear\tstorage\tdecor"
        } else {
            "record\tseed\tbuilding_x\tbuilding_y\tlevel\tanchor_x\tanchor_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
        }
    )?;
    let mut count = 0;
    for address in query.addresses(&world) {
        let Some(building) = world
            .buildings_in_chunk(address.chunk())
            .into_iter()
            .find(|plan| plan.id == address)
        else {
            continue;
        };
        let Some(stack) = &building.resolved_storeys else {
            continue;
        };
        for floor in stack
            .floors
            .iter()
            .filter(|f| query.level.is_none_or(|l| l == f.level))
        {
            for room in building.domestic_rooms(floor.level) {
                let Some(program) = &room.bedroom else {
                    continue;
                };
                count += 1;
                if query.candidates {
                    writeln!(
                        out,
                        "{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{:?}\t{:?}\t{:?}\t{}\t{}\t{}\t{}",
                        query.seed,
                        address.x,
                        address.y,
                        floor.level,
                        room.anchor.x,
                        room.anchor.y,
                        building.kind,
                        program.layout,
                        program.size,
                        program.tier,
                        program.area,
                        program.clear_area,
                        program.storage.len(),
                        program.decorations.len()
                    )?;
                } else {
                    export(&mut out, query.seed, &building, floor, room, program)?;
                }
            }
        }
    }
    out.flush()?;
    if count == 0 && query.address.is_some() {
        return Err("no fitted bedroom at the selected address, level or search radius".into());
    }
    Ok(())
}
