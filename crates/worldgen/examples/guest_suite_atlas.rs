//! Export signed suite zones, fixtures and walks from actual regional properties.
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    BuildingPlan, Point,
    furnishing::lodging::{GuestRoom, guest_rooms},
    hall_hotel::HallHotelProgram,
    regional::RegionalWorld,
    storeys::{FloorEdgeKind, FloorPlan},
};

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn step(p: Point, facing: u8) -> Point {
    let (dx, dy) = DIRECTIONS[usize::from(facing)];
    Point::new(p.x + dx, p.y + dy)
}

fn walk(
    floor: &FloorPlan,
    cells: &BTreeSet<Point>,
    solids: &BTreeSet<Point>,
    from: Point,
    goal: Point,
) -> Option<Vec<Point>> {
    let mut parents = BTreeMap::from([(from, from)]);
    let mut queue = VecDeque::from([from]);
    while let Some(at) = queue.pop_front() {
        if at == goal {
            let mut result = vec![at];
            while *result.last()? != from {
                result.push(parents[result.last()?]);
            }
            result.reverse();
            return Some(result);
        }
        for facing in 0..4 {
            let next = step(at, facing);
            if cells.contains(&next)
                && !solids.contains(&next)
                && floor
                    .edge_between(at, next)
                    .is_none_or(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
                && let std::collections::btree_map::Entry::Vacant(entry) = parents.entry(next)
            {
                entry.insert(at);
                queue.push_back(next);
            }
        }
    }
    None
}

struct SuiteExport<'a, W> {
    out: &'a mut W,
    seed: u64,
    version: u32,
    building: Point,
    floor: &'a FloorPlan,
    room: &'a GuestRoom,
}

impl<W: Write> SuiteExport<'_, W> {
    fn row(
        &mut self,
        record: &str,
        label: &str,
        at: Option<Point>,
        to: Option<Point>,
        value: impl std::fmt::Display,
    ) -> io::Result<()> {
        let address = |p: Option<Point>| {
            p.map(|p| format!("{}\t{}", p.x, p.y))
                .unwrap_or_else(|| "\t".into())
        };
        writeln!(
            self.out,
            "{record}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{label}\t{}\t{}\t{value}",
            self.seed,
            self.version,
            self.building.x,
            self.building.y,
            self.floor.level,
            self.room.entrance.x,
            self.room.entrance.y,
            address(at),
            address(to)
        )
    }

    fn path(&mut self, label: &str, points: &[Point]) -> io::Result<()> {
        for (i, segment) in points.windows(2).enumerate() {
            self.row("path", label, Some(segment[0]), Some(segment[1]), i)?;
        }
        Ok(())
    }

    fn export(&mut self) -> io::Result<()> {
        let room = self.room;
        let floor = self.floor;
        let plan = room.suite.as_ref();
        let bedroom = floor.room_region(room.entrance, |_| true);
        let bathing = floor.room_region(room.bath_door, |_| true);
        let owned: BTreeSet<_> = bedroom.union(&bathing).copied().collect();
        let solids: BTreeSet<_> = floor
            .props
            .iter()
            .filter(|slot| owned.contains(&slot.point))
            .map(|slot| slot.point)
            .collect();
        let layout = plan.map_or_else(|| "Archived".into(), |p| format!("{:?}", p.layout));
        self.row("suite", &layout, None, None, format!("{:?}", room.style))?;
        self.row("access", &format!("{:?}", room.access), None, None, "")?;
        let (guest_area, bath_area) = plan.map_or((bedroom.len(), bathing.len()), |p| {
            (p.guest_area, p.bath_area)
        });
        for (label, count) in [
            ("Guest", guest_area),
            ("Bath", bath_area),
            ("Net", guest_area + bath_area),
        ] {
            self.row("area", label, None, None, count)?;
        }
        self.row("cell", "Approach", Some(room.outside), None, "")?;
        for (label, inside, outside) in [
            ("Guest", room.entrance, room.outside),
            ("Bath", room.bath_door, room.bath_approach),
        ] {
            self.row("threshold", label, Some(inside), Some(outside), "")?;
        }
        for edge in &floor.edges {
            if owned.contains(&edge.a) || owned.contains(&edge.b) {
                let (name, anchor) = match edge.kind {
                    FloorEdgeKind::Wall => ("Wall", String::new()),
                    FloorEdgeKind::Window => ("Window", String::new()),
                    FloorEdgeKind::Door { anchor } => {
                        ("Door", format!("{},{}", anchor.x, anchor.y))
                    }
                };
                self.row("edge", name, Some(edge.a), Some(edge.b), anchor)?;
            }
        }
        for slot in floor.props.iter().filter(|s| solids.contains(&s.point)) {
            let label = room
                .bath
                .iter()
                .find(|bath| bath.slot.point == slot.point)
                .map_or_else(|| format!("{:?}", slot.role), |f| format!("{:?}", f.kind));
            self.row(
                "fixture",
                &label,
                Some(slot.point),
                Some(step(slot.point, slot.facing)),
                slot.facing,
            )?;
        }
        if let Some(plan) = plan {
            self.row("finish", &format!("{:?}", plan.tier), None, None, "")?;
            for zone in &plan.zones {
                let label = format!("{:?}", zone.kind);
                for &p in &zone.cells {
                    self.row("cell", &label, Some(p), None, "")?;
                }
                for &p in &zone.fixtures {
                    self.row("zone-fixture", &label, Some(p), None, "")?;
                }
                for &p in &zone.contacts {
                    self.row("use", &label, Some(p), None, "")?;
                }
            }
            for decor in &plan.decorations {
                self.row(
                    "decor",
                    &format!("{:?}", decor.kind),
                    Some(decor.support.point),
                    None,
                    decor.support.facing,
                )?;
            }
            self.path("Bath", &plan.bath_route)?;
        } else {
            self.row("finish", "Archived", None, None, "")?;
            for (label, cells) in [("Bedroom", &bedroom), ("Bathing", &bathing)] {
                for &p in cells {
                    self.row("cell", label, Some(p), None, "")?;
                }
            }
            if let Some(route) = walk(floor, &owned, &solids, room.entrance, room.bath_door) {
                self.path("Bath", &route)?;
            }
        }
        for (index, bed) in room.beds.iter().enumerate() {
            self.row("use", "Bed", Some(bed.approach), Some(bed.head), "")?;
            if let Some(route) = walk(floor, &owned, &solids, room.entrance, bed.approach) {
                self.path(&format!("Bed{}", index + 1), &route)?;
            }
        }
        for (label, wall) in [("Painting", room.painting), ("Mirror", room.mirror)] {
            if let Some(wall) = wall {
                self.row("decor", label, Some(wall.point), None, wall.facing)?;
            }
        }
        if let Some((slot, kind)) = room.adornment {
            self.row(
                "decor",
                &format!("{kind:?}"),
                Some(slot.point),
                None,
                slot.facing,
            )?;
        }
        Ok(())
    }
}

fn export(out: &mut impl Write, region: &RegionalWorld, building: &BuildingPlan) -> io::Result<()> {
    if let Some(storeys) = building.resolved_storeys.as_ref() {
        for floor in &storeys.floors {
            for room in guest_rooms(building, floor.level) {
                SuiteExport {
                    out,
                    seed: region.seed(),
                    version: region.version(),
                    building: building.id,
                    floor,
                    room,
                }
                .export()?;
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [seed, version, address @ ..] = args.as_slice() else {
        return Err("usage: guest_suite_atlas SEED VERSION [BUILDING_X BUILDING_Y]".into());
    };
    let region = RegionalWorld::with_version(seed.parse()?, version.parse()?)
        .ok_or("unknown regional seed or version")?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tgenerator\tbuilding_x\tbuilding_y\tlevel\tentrance_x\tentrance_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    match address {
        [] => {
            let mixed = region.first_corridor_hotel().map(|p| p.plan());
            let dining = region
                .first_hall_hotel(HallHotelProgram::Dining34)
                .map(|p| p.plan());
            let compact = region
                .first_hall_hotel(HallHotelProgram::Compact32)
                .map(|p| p.plan());
            for plan in [mixed, dining, compact].into_iter().flatten() {
                export(&mut out, &region, plan)?;
            }
            for motel in region.motels().iter().take(2) {
                export(&mut out, &region, motel.plan())?;
            }
        }
        [x, y] => {
            let id = Point::new(x.parse()?, y.parse()?);
            let plan = region
                .hall_hotel_building_on(id, 0)
                .map(|p| p.plan())
                .or_else(|| region.hotel_building_at(id).map(|p| p.plan()))
                .or_else(|| region.motel_building_at(id).map(|p| p.plan()))
                .filter(|p| p.id == id)
                .ok_or("building address is not a generated lodging entrance")?;
            export(&mut out, &region, plan)?;
        }
        _ => return Err("expected a signed building x/y pair".into()),
    }
    out.flush()?;
    Ok(())
}
