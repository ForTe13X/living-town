//! Export fitted hospital lift stacks, plan cells and retained adjacent fixtures.
use std::{
    error::Error,
    io::{self, BufWriter, Write},
};

use worldgen::{
    Point, RoomKind,
    regional::{HOSPITAL_LIFT_REGION_GENERATOR_VERSION as VERSION, HospitalLift, RegionalWorld},
    storeys::{FloorCellKind as Cell, FloorEdgeKind},
};

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
// Hospital storey_elevation in Bevy uses this spacing for the car and the floor.
const STOREY_MM: i32 = 3_200;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (seed, selected) = match args.as_slice() {
        [seed] => (seed.parse()?, None),
        [seed, x, y] => (seed.parse()?, Some(Point::new(x.parse()?, y.parse()?))),
        _ => return Err("usage: hospital_lift_plan SEED [HOSPITAL_X HOSPITAL_Y]".into()),
    };
    let world = RegionalWorld::with_version(seed, VERSION).ok_or("missing generated region")?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tbuilding_x\tbuilding_y\tlevel\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    let mut exported = false;
    for lift in world.hospital_lifts() {
        if selected.is_none_or(|id| id == lift.hospital) {
            export(&mut out, &world, lift)?;
            exported = true;
        }
    }
    if !exported {
        return Err("no fitted lift at this address".into());
    }
    out.flush()?;
    Ok(())
}

fn export(out: &mut impl Write, world: &RegionalWorld, lift: &HospitalLift) -> io::Result<()> {
    let campus = world
        .medical_campuses()
        .iter()
        .find(|c| c.entrance == lift.hospital)
        .expect("lift belongs to a campus");
    let stack = campus
        .building()
        .resolved_storeys
        .as_deref()
        .expect("lift stack is resolved");
    let (dx, dy) = DIRECTIONS[usize::from(lift.facing)];
    for stop in &lift.landings {
        let level = stop.level;
        let floor = stack
            .floor(level)
            .expect("signed landing lies on its floor");
        let mut row = |record: &str, label: &str, at: Point, to: Point, value: &str| {
            writeln!(
                out,
                "{record}\t{}\t{}\t{}\t{level}\t{label}\t{}\t{}\t{}\t{}\t{value}",
                world.seed(),
                lift.hospital.x,
                lift.hospital.y,
                at.x,
                at.y,
                to.x,
                to.y
            )
        };
        row(
            "level",
            if level == 0 { "Grade" } else { "Upper" },
            stop.landing,
            stop.door,
            &(i32::from(level) * STOREY_MM).to_string(),
        )?;
        row(
            "boarding",
            "Signed entrance",
            stop.landing,
            stop.cab,
            &lift.facing.to_string(),
        )?;
        for &p in &lift.mouth {
            row(
                "gate",
                "Landing door plane",
                p,
                Point::new(p.x + dx, p.y + dy),
                "",
            )?;
        }
        for cell in &floor.cells {
            let label = match cell.kind {
                Cell::Wall => "Wall".to_string(),
                Cell::Door => "Door".to_string(),
                Cell::Opening if lift.contains(cell.point) => "Lift shaft".to_string(),
                Cell::Opening => "Stair opening".to_string(),
                Cell::Room(kind) => format!("{kind:?}"),
            };
            row("cell", &label, cell.point, cell.point, "")?;
        }
        for e in &floor.edges {
            let label = match e.kind {
                FloorEdgeKind::Wall => "Wall",
                FloorEdgeKind::Window => "Window",
                FloorEdgeKind::Door { .. } => "Door",
            };
            row("edge", label, e.a, e.b, "")?;
        }
        let other = *lift
            .mouth
            .iter()
            .find(|&&p| p != stop.door)
            .expect("two mouth cells");
        let lateral = (stop.door.x - other.x, stop.door.y - other.y);
        for lane in 1..=2 {
            let start = Point::new(
                stop.landing.x + lateral.0 * lane,
                stop.landing.y + lateral.1 * lane,
            );
            let end = Point::new(start.x - 3 * dx, start.y - 3 * dy);
            for depth in 0..=3 {
                let p = Point::new(start.x - depth * dx, start.y - depth * dy);
                assert_eq!(floor.cell(p), Some(Cell::Room(RoomKind::Circulation)));
                assert!(floor.props.iter().all(|slot| slot.point != p));
            }
            row(
                "bypass",
                "Retained public lane",
                start,
                end,
                &lane.to_string(),
            )?;
        }
        for stair in &stack.stairs {
            for (at, to, label) in [
                (stair.lower, stair.upper, "Lower landing"),
                (stair.upper, stair.lower, "Upper landing"),
            ] {
                if at.level != level {
                    continue;
                }
                row("stair", label, at.point, to.point, &to.level.to_string())?;
                for &p in &stair.treads {
                    row("tread", label, p, p, "")?;
                }
            }
        }
        for slot in &floor.props {
            let (x, y) = DIRECTIONS[usize::from(slot.facing)];
            let contact = Point::new(slot.point.x + x, slot.point.y + y);
            row(
                "fixture",
                &format!("{:?}", slot.role),
                slot.point,
                contact,
                "",
            )?;
        }
        for ward in world
            .ward_observations(lift.hospital)
            .iter()
            .filter(|ward| ward.doorway.level == level)
        {
            row(
                "ward",
                &format!("{:?}", ward.layout),
                ward.doorway.point,
                ward.inside,
                "",
            )?;
            for bed in &ward.beds {
                row("bed", "Cot", bed.head.point, bed.foot, "")?;
            }
            for supply in &ward.supplies {
                row("supply", "Ward shelf", supply.slot.point, supply.stand, "")?;
            }
        }
    }
    Ok(())
}
