//! Export signed warehouse zones, separator crossings, doors, and receiving routes.
use std::{
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    Point, PropRole, RoomKind,
    regional::{RegionalWorld, WorksAddress, WorksTenantKind},
    storeys::{FloorCellKind, FloorEdgeKind},
};

const CARDINAL: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn export(
    out: &mut impl Write,
    region: &RegionalWorld,
    site: &WorksAddress,
) -> Result<(), Box<dyn Error>> {
    let tenant = site.tenant;
    let floor = site
        .plan()
        .resolved_storeys
        .as_ref()
        .and_then(|plan| plan.floor(0))
        .ok_or("missing warehouse ground floor")?;
    let district = region
        .works_districts()
        .iter()
        .find(|d| d.tenants.iter().any(|a| a.tenant.door == tenant.door))
        .ok_or("missing warehouse district")?;
    let layout = site.warehouse_layout();
    let mut row = |record: &str, label: &str, a: Point, b: Point, value: &str| {
        writeln!(
            out,
            "{record}\t{}\t{}\t{}\t{}\t{label}\t{}\t{}\t{}\t{}\t{value}",
            region.seed(),
            region.version(),
            tenant.door.x,
            tenant.door.y,
            a.x,
            a.y,
            b.x,
            b.y
        )
    };
    row(
        "site",
        &format!("{:?}", district.kind),
        tenant.door,
        tenant.point(0, 1),
        &format!("{} × {}", tenant.width, tenant.depth),
    )?;
    for cell in &floor.cells {
        let physical = match cell.kind {
            FloorCellKind::Wall => "Wall",
            FloorCellKind::Door => "Door",
            FloorCellKind::Opening => "Void",
            FloorCellKind::Room(_) => "Floor",
        };
        let program = match cell.kind {
            FloorCellKind::Room(room) => layout
                .and_then(|fit| fit.zone_at(cell.point))
                .map_or_else(|| format!("{room:?}"), |kind| format!("{kind:?}")),
            _ => physical.into(),
        };
        row("cell", &program, cell.point, cell.point, physical)?;
    }
    for edge in &floor.edges {
        row("edge", &format!("{:?}", edge.kind), edge.a, edge.b, "")?;
    }
    for fixture in &floor.props {
        row(
            "fixture",
            &format!("{:?}", fixture.role),
            fixture.point,
            fixture.point,
            "",
        )?;
    }
    for rack in region.industrial_stock_racks(site.plan(), floor) {
        row(
            "stock_rack",
            &format!("{:?}", rack.kind),
            rack.slot.point,
            rack.stand,
            if rack.dock { "Dock" } else { "" },
        )?;
    }
    for fixture in floor.props.iter().filter(|s| {
        s.role == PropRole::Counter
            && floor.cell(s.point) == Some(FloorCellKind::Room(RoomKind::Service))
    }) {
        if let Some(working) = (0..4).find_map(|offset| {
            let dir = (usize::from(fixture.facing) + offset) % 4;
            let (dx, dy) = CARDINAL[dir];
            let p = Point::new(fixture.point.x + dx, fixture.point.y + dy);
            (floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Service))
                && floor.props.iter().all(|slot| slot.point != p)
                && floor.edge_between(fixture.point, p).is_none())
            .then_some(p)
        }) {
            row("dispatch", "Dispatch", fixture.point, working, "")?;
        }
    }
    for (index, lane) in site.receiving_routes().enumerate() {
        let name = format!("Dock {}", index + 1);
        let Some(bay) = lane.bay else {
            continue;
        };
        let length = lane.route.len().saturating_sub(1).to_string();
        row("dock", &name, bay.anchor, bay.contact, &length)?;
        row("rack", &name, lane.receiver, bay.contact, "")?;
        for (leaf, approach) in bay.leaves.into_iter().zip(bay.approaches) {
            row("shutter", &name, leaf, approach, "")?;
        }
        for tile in bay.staging {
            row("staging", &name, tile, tile, "")?;
        }
        if let Some(control) = bay.control {
            row("control", &name, control, control, "")?;
        }
        // Only the head of the local loading apron belongs on the one-building sheet.
        for pair in lane.route[lane.route.len().saturating_sub(7)..].windows(2) {
            row("cart", &name, pair[0], pair[1], "")?;
        }
    }
    if let Some(layout) = layout {
        for &[a, b] in &layout.partition {
            let edge = floor
                .edge_between(a, b)
                .ok_or("partition is absent from the floor")?;
            if !matches!(edge.kind, FloorEdgeKind::Wall | FloorEdgeKind::Window) {
                return Err("a proposed partition edge still permits walking".into());
            }
            row("partition", "Mesh", a, b, "")?;
        }
        for &[a, b] in &layout.openings {
            row("opening", "Clear crossing", a, b, "")?;
        }
        for (index, dock) in layout.receiving.iter().enumerate() {
            let name = format!("Dock {}", index + 1);
            row("handling", &name, dock.door, dock.contact, "")?;
            row("handling_rack", &name, dock.rack, dock.contact, "")?;
            for pair in dock.route.windows(2) {
                row("carry", &name, pair[0], pair[1], "")?;
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [seed, version, addresses @ ..] = args.as_slice() else {
        return Err("usage: warehouse_partition_plan SEED VERSION X Y [X Y ...]".into());
    };
    if addresses.is_empty() || !addresses.len().is_multiple_of(2) {
        return Err("expected one or more signed warehouse entrance pairs".into());
    }
    let world = RegionalWorld::with_version(seed.parse()?, version.parse()?)
        .ok_or("invalid regional seed or version")?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tgenerator\tbuilding_x\tbuilding_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    for pair in addresses.chunks_exact(2) {
        let id = Point::new(pair[0].parse()?, pair[1].parse()?);
        let site = world
            .works_tenant_at(id)
            .filter(|site| site.tenant.door == id && site.tenant.kind == WorksTenantKind::Warehouse)
            .ok_or("address is not a warehouse entrance")?;
        export(&mut out, &world, site)?;
    }
    out.flush()?;
    Ok(())
}
