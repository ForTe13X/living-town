//! Export a generated hotel in world coordinates to a tab-separated table.
//! Usage: hotel_floor_plan SEED ENTRY_X ENTRY_Y INWARD_X INWARD_Y [VERSION]
use std::error::Error;
use std::io::{self, BufWriter, Write};
use worldgen::{
    Point,
    hotel::{HotelSite, HotelSpace},
    storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition},
};
fn label(space: HotelSpace) -> (&'static str, Option<u8>) {
    use HotelSpace::*;
    match space {
        Lobby => ("Lobby", None),
        Bar => ("Bar", None),
        Dining => ("Dining", None),
        Kitchen => ("Kitchen", None),
        Staff => ("Staff", None),
        Storage => ("Storage", None),
        Transfer => ("Transfer", None),
        Hall => ("Hall", None),
        Stairwell => ("Stairwell", None),
        Lounge => ("Lounge", None),
        Terrace => ("Terrace", None),
        Guest { index } => ("Guest", Some(index)),
        Bath { index } => ("Bath", Some(index)),
        Balcony { index } => ("Balcony", Some(index)),
    }
}
struct Row<'a> {
    record: &'a str,
    level: i8,
    point: Point,
    to: Option<Point>,
    label: &'a str,
    index: Option<u8>,
    anchor: Option<Point>,
    value: String,
}
impl<'a> Row<'a> {
    fn new(record: &'a str, level: i8, point: Point, label: &'a str) -> Self {
        Self {
            record,
            level,
            point,
            to: None,
            label,
            index: None,
            anchor: None,
            value: String::new(),
        }
    }
    fn write(self, out: &mut impl Write) -> io::Result<()> {
        let pair = |p: Option<Point>| {
            p.map(|v| (v.x.to_string(), v.y.to_string()))
                .unwrap_or_default()
        };
        let (x, y) = pair(self.to);
        let (ax, ay) = pair(self.anchor);
        writeln!(
            out,
            "{}\t{}\t{}\t{}\t{x}\t{y}\t{}\t{}\t{ax}\t{ay}\t{}",
            self.record,
            self.level,
            self.point.x,
            self.point.y,
            self.label,
            self.index.map(|i| i.to_string()).unwrap_or_default(),
            self.value
        )
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [seed, x, y, dx, dy, revision @ ..] = args.as_slice() else {
        return Err(
            "usage: hotel_floor_plan SEED ENTRY_X ENTRY_Y INWARD_X INWARD_Y [VERSION]".into(),
        );
    };
    use worldgen::regional::{HOTEL_REGION_GENERATOR_VERSION, REGION_GENERATOR_VERSION};
    let version = match revision {
        [] => HOTEL_REGION_GENERATOR_VERSION,
        [v] => v.parse()?,
        _ => return Err("expected at most one generator version".into()),
    };
    if !(HOTEL_REGION_GENERATOR_VERSION..=REGION_GENERATOR_VERSION).contains(&version) {
        return Err("unsupported hotel version".into());
    }
    let site = HotelSite {
        version,
        entrance: Point::new(x.parse()?, y.parse()?),
        inward: Point::new(dx.parse()?, dy.parse()?),
    };
    let seed = seed.parse()?;
    let model = site.plan(seed);
    let storeys = model.resolved_storeys.unwrap();
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tlevel\tx\ty\tto_x\tto_y\tlabel\tindex\tanchor_x\tanchor_y\tvalue"
    )?;
    let mut header = Row::new("site", 0, site.entrance, "Hotel");
    header.to = Some(site.inward);
    header.value = format!("{:?}", site.program(seed));
    header.write(&mut out)?;
    for floor in &storeys.floors {
        let z = floor.level;
        for cell in &floor.cells {
            let (kind, index) = (cell.kind != FloorCellKind::Opening)
                .then(|| site.space_at(seed, cell.point, z))
                .flatten()
                .map(label)
                .unwrap_or(("Opening", None));
            let mut row = Row::new("cell", z, cell.point, kind);
            row.index = index;
            row.write(&mut out)?;
        }
        for edge in &floor.edges {
            let kind = match edge.kind {
                FloorEdgeKind::Wall => "Wall",
                FloorEdgeKind::Window => "Window",
                FloorEdgeKind::Door { .. } => "Door",
            };
            let mut row = Row::new("edge", z, edge.a, kind);
            row.to = Some(edge.b);
            if let FloorEdgeKind::Door { anchor } = edge.kind {
                row.anchor = Some(anchor);
                if let Some((_, locked)) = site.private_latch(
                    seed,
                    StoreyPosition {
                        point: anchor,
                        level: z,
                    },
                ) {
                    row.value = if locked { "locked" } else { "unlocked" }.into();
                }
            }
            row.write(&mut out)?;
        }
        for prop in &floor.props {
            let name = format!("{:?}", prop.role);
            let mut row = Row::new("prop", z, prop.point, &name);
            row.value = prop.facing.to_string();
            row.write(&mut out)?;
            if z == 0
                && let Some(station) = site.kitchen_station(prop.point)
            {
                let face = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(prop.facing)];
                let label = format!("{station:?}");
                let mut row = Row::new("station", z, prop.point, &label);
                row.to = Some(Point::new(prop.point.x + face.0, prop.point.y + face.1));
                row.write(&mut out)?;
            }
        }
        for g in site
            .guest_rooms(seed, z)
            .into_iter()
            .chain(site.terrace_rooms(seed, z))
        {
            for (kind, inside, outside) in [
                ("Guest", g.entrance, g.outside),
                ("Bath", g.bath_door, g.bath_approach),
            ]
            .into_iter()
            .chain(g.terrace_door.map(|(a, b)| ("Balcony", a, b)))
            {
                let mut row = Row::new("threshold", z, inside, kind);
                row.index = Some(g.index);
                row.to = Some(outside);
                row.value = g.furnishing.to_string();
                row.write(&mut out)?;
            }
        }
    }
    for (index, flight) in storeys.stairs.iter().enumerate() {
        let mut row = Row::new("stair", flight.lower.level, flight.lower.point, "Flight");
        row.index = Some(index as u8);
        row.to = Some(flight.upper.point);
        row.value = flight.upper.level.to_string();
        row.write(&mut out)?;
        for (step, point) in flight.treads.iter().enumerate() {
            let mut row = Row::new("tread", flight.lower.level, *point, "Tread");
            row.index = Some(index as u8);
            row.value = step.to_string();
            row.write(&mut out)?;
        }
    }
    out.flush()?;
    Ok(())
}
