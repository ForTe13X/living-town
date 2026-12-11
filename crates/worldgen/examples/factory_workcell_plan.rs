//! Export generated factory machine footprints, signed supports and operating walks.
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    IndustrialSite, Point, PropRole,
    regional::{FactoryMachineKind, FactorySector, RegionalWorld},
    storeys::{FloorEdgeKind, FloorPlan},
};

const STEPS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn neighbor(point: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(point.x + dx, point.y + dy)
}

fn crosses(floor: &FloorPlan, from: Point, to: Point) -> bool {
    !floor
        .edge_between(from, to)
        .is_some_and(|e| matches!(e.kind, FloorEdgeKind::Wall | FloorEdgeKind::Window))
}

fn paths(floor: &FloorPlan, free: &BTreeSet<Point>, start: Point) -> BTreeMap<Point, Point> {
    let mut parents = BTreeMap::from([(start, start)]);
    let mut frontier = VecDeque::from([start]);
    while let Some(from) = frontier.pop_front() {
        for direction in STEPS {
            let to = neighbor(from, direction);
            if free.contains(&to)
                && crosses(floor, from, to)
                && let std::collections::btree_map::Entry::Vacant(slot) = parents.entry(to)
            {
                slot.insert(from);
                frontier.push_back(to);
            }
        }
    }
    parents
}

fn trace(parents: &BTreeMap<Point, Point>, start: Point, mut to: Point) -> Option<Vec<Point>> {
    let mut route = vec![to];
    while to != start {
        to = *parents.get(&to)?;
        route.push(to);
    }
    route.reverse();
    Some(route)
}

fn export(
    out: &mut impl Write,
    world: &RegionalWorld,
    site: IndustrialSite,
) -> Result<(), Box<dyn Error>> {
    let sector = site.factory.ok_or("site is not a process factory")?;
    let plan = site.plan();
    let floor = plan
        .resolved_storeys
        .as_ref()
        .and_then(|plan| plan.floor(0))
        .ok_or("missing factory grade floor")?;
    let machines: Vec<_> = site.machines().collect();
    let support: BTreeMap<_, _> = site
        .workcells()
        .flat_map(|cell| {
            cell.supports
                .into_iter()
                .flatten()
                .map(move |s| (s.point, (cell.machine, s)))
        })
        .collect();
    let occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let free: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|cell| cell.kind.walkable() && !occupied.contains(&cell.point))
        .map(|cell| cell.point)
        .collect();
    let mut row = |record: &str, label: &str, a: Point, b: Point, value: &str| {
        writeln!(
            out,
            "{record}\t{}\t{}\t{}\t{}\t{label}\t{}\t{}\t{}\t{}\t{value}",
            world.seed(),
            world.version(),
            site.id.x,
            site.id.y,
            a.x,
            a.y,
            b.x,
            b.y,
        )
    };
    let [dx, dy] = site.forward;
    row(
        "site",
        &format!("{sector:?}"),
        site.id,
        neighbor(site.id, (dx, dy)),
        "",
    )?;
    let doors = [
        ("Personnel", site.id),
        ("Receiving", site.loading_door),
        ("Stockroom", site.stockroom_door),
    ];
    for (label, door) in doors {
        row("door", label, door, door, "")?;
    }
    for cell in &floor.cells {
        let department = site.department_at(cell.point);
        let label = department.map_or_else(|| format!("{:?}", cell.kind), |d| format!("{d:?}"));
        row(
            "cell",
            &label,
            cell.point,
            cell.point,
            &format!("{:?}", cell.kind),
        )?;
    }
    for edge in &floor.edges {
        row("edge", &format!("{:?}", edge.kind), edge.a, edge.b, "")?;
    }
    for slot in floor
        .props
        .iter()
        .filter(|s| !support.contains_key(&s.point))
    {
        row(
            "fixture",
            &format!("{:?}", slot.role),
            slot.point,
            slot.point,
            &slot.facing.to_string(),
        )?;
    }
    for (&base, &(machine, s)) in &support {
        if !occupied.contains(&base)
            || !world.ground_detail_blocks_at(base)
            || !free.contains(&s.contact)
            || neighbor(base, STEPS[usize::from(s.facing)]) != s.contact
            || !crosses(floor, base, s.contact)
        {
            return Err(format!("invalid signed solidity or contact at {base:?}").into());
        }
        row(
            "support",
            &format!("{:?}", s.kind),
            base,
            s.contact,
            &format!("{},{},{}", machine.anchor.x, machine.anchor.y, s.facing),
        )?;
    }
    for machine in &machines {
        let name = format!("{:?}", machine.kind);
        let mut count = 0;
        for slot in &floor.props {
            if machine.local_cell(slot.point).is_some() {
                let expected = if slot.point == machine.anchor {
                    sector.control()
                } else {
                    PropRole::MachineFrame
                };
                if slot.role != expected {
                    return Err(format!("unexpected machine footprint fixture {slot:?}").into());
                }
                row("footprint", &name, slot.point, machine.anchor, "")?;
                count += 1;
            }
        }
        if count != machine.width * machine.depth || !free.contains(&machine.operator) {
            return Err(format!("invalid footprint or operator at {:?}", machine.anchor).into());
        }
        row(
            "machine",
            &name,
            machine.anchor,
            machine.operator,
            &format!("{} × {}", machine.width, machine.depth),
        )?;
    }
    let contacts: BTreeSet<_> = floor
        .props
        .iter()
        .filter(|s| s.role == PropRole::Shelf)
        .flat_map(|slot| {
            STEPS
                .map(|dir| neighbor(slot.point, dir))
                .into_iter()
                .filter(|&stand| {
                    free.contains(&stand)
                        && floor.cell(slot.point) == floor.cell(stand)
                        && crosses(floor, slot.point, stand)
                })
        })
        .chain(machines.iter().map(|m| m.operator))
        .chain(doors.iter().map(|&(_, door)| door))
        .collect();
    for &from in &contacts {
        let parents = paths(floor, &free, from);
        for &to in &contacts {
            let steps = trace(&parents, from, to)
                .map_or_else(|| "unreachable".into(), |path| (path.len() - 1).to_string());
            row("distance", "", from, to, &steps)?;
        }
    }
    use FactoryMachineKind::{
        FillingLine, HeadSaw, InspectionBench, Kettle, Loom, MetalCutoff, Planer, TurningCenter,
        Winder,
    };
    let stages: &[_] = match sector {
        FactorySector::WoodProducts => &[(HeadSaw, Planer, "Rough boards")],
        FactorySector::TextileMill => &[(Winder, Loom, "Spools")],
        FactorySector::FoodProcessing => &[(Kettle, FillingLine, "Fruit mash")],
        FactorySector::Metalworking => &[
            (MetalCutoff, TurningCenter, "Steel blanks"),
            (TurningCenter, InspectionBench, "Turned sleeves"),
        ],
    };
    for &(upstream, downstream, product) in stages {
        let links = machines
            .iter()
            .filter(|m| m.kind == upstream)
            .flat_map(|a| {
                machines
                    .iter()
                    .filter(move |m| m.kind == downstream)
                    .map(move |b| (a.operator, b.operator))
            });
        for (index, (from, to)) in links.enumerate() {
            let name = format!("{product} {}", index + 1);
            let path = trace(&paths(floor, &free, from), from, to).ok_or("no operating route")?;
            row("relay", &name, from, to, &(path.len() - 1).to_string())?;
            for step in path.windows(2) {
                row("walk", &name, step[0], step[1], "")?;
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seed = args.next().ok_or("seed")?.parse()?;
    let version = args.next().ok_or("generator version")?.parse()?;
    let points = args.map(|s| s.parse()).collect::<Result<Vec<i32>, _>>()?;
    if points.is_empty() || points.len() % 2 != 0 {
        return Err("usage: factory_workcell_plan SEED VERSION X Y [X Y ...]".into());
    }
    let world = RegionalWorld::with_version(seed, version).ok_or("invalid regional version")?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tgenerator\tbuilding_x\tbuilding_y\tlabel\tx\ty\tto_x\tto_y\tvalue"
    )?;
    for pair in points.chunks_exact(2) {
        let id = Point::new(pair[0], pair[1]);
        let site = world
            .industrial_sites()
            .iter()
            .copied()
            .find(|site| site.id == id)
            .ok_or_else(|| format!("factory not found at {id:?}"))?;
        export(&mut out, &world, site)?;
    }
    Ok(())
}
