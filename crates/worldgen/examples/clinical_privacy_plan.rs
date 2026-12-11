//! Export actual examination-room geometry, signed working routes and planar privacy samples.
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry},
    error::Error,
    io::{self, BufWriter, Write},
};
use worldgen::{
    Point, PropRole,
    regional::{MedicalExamWorkgroup, MedicalStretcherTransfer, RegionalWorld},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

const CARDINAL: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const PANEL_HALF_M: f64 = 0.483;
type Segment = [Point; 2];
type Vector = [f64; 2];

fn offset(p: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

fn ordered(a: Point, b: Point) -> Segment {
    [a.min(b), a.max(b)]
}

fn center(p: Point) -> Vector {
    [f64::from(p.x), f64::from(p.y)]
}

fn crosses(from: Vector, to: Vector, [a, b]: Segment) -> bool {
    let normal = usize::from(a.x == b.x);
    let tangent = 1 - normal;
    let a = center(a);
    let b = center(b);
    let span = to[normal] - from[normal];
    if span == 0. {
        return false;
    }
    let t = ((a[normal] + b[normal]) * 0.5 - from[normal]) / span;
    let strike = from[tangent] + t * (to[tangent] - from[tangent]);
    0. < t && t < 1. && (strike - a[tangent]).abs() < PANEL_HALF_M - 1e-9
}

fn visible_without_screen(
    floor: &FloorPlan,
    cells: &BTreeSet<Point>,
    panels: &[Segment],
    hall: Point,
    from: Vector,
    to: Vector,
) -> bool {
    let samples = ((to[0] - from[0]).abs() + (to[1] - from[1]).abs()) * 128.;
    let samples = samples.ceil().max(1.) as u32;
    let mut previous = hall;
    for i in 1..=samples {
        let t = f64::from(i) / f64::from(samples);
        let [x, y] = std::array::from_fn(|axis| from[axis] + t * (to[axis] - from[axis]));
        let here = Point::new(x.round() as i32, y.round() as i32);
        let clear = |a, b| {
            cells.contains(&b)
                && (panels.contains(&ordered(a, b))
                    || floor
                        .edge_between(a, b)
                        .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. })))
        };
        match previous.x.abs_diff(here.x) + previous.y.abs_diff(here.y) {
            0 => continue,
            1 if clear(previous, here) => {}
            2 if [
                Point::new(previous.x, here.y),
                Point::new(here.x, previous.y),
            ]
            .into_iter()
            .any(|corner| clear(previous, corner) && clear(corner, here)) => {}
            _ => return false,
        }
        previous = here;
    }
    true
}

fn paths(floor: &FloorPlan, free: &BTreeSet<Point>, start: Point) -> BTreeMap<Point, Point> {
    let mut parents = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        for d in CARDINAL {
            let q = offset(p, d);
            if free.contains(&q)
                && floor
                    .edge_between(p, q)
                    .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                && let Entry::Vacant(v) = parents.entry(q)
            {
                v.insert(p);
                queue.push_back(q);
            }
        }
    }
    parents
}

struct Sheet<'a, W> {
    out: &'a mut W,
    seed: u64,
    version: u32,
    campus: Point,
    floor: &'a FloorPlan,
    group: &'a MedicalExamWorkgroup,
}

impl<W: Write> Sheet<'_, W> {
    fn row(&mut self, kind: &str, label: &str, from: Vector, to: Vector) -> io::Result<()> {
        writeln!(
            self.out,
            "{kind}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{label}\t{}\t{}\t{}\t{}",
            self.seed,
            self.version,
            self.campus.x,
            self.campus.y,
            self.floor.level,
            self.group.room.point.x,
            self.group.room.point.y,
            from[0],
            from[1],
            to[0],
            to[1],
        )
    }

    fn points(&mut self, kind: &str, label: &str, from: Point, to: Point) -> io::Result<()> {
        self.row(kind, label, center(from), center(to))
    }

    fn export(&mut self, transfer: Option<&MedicalStretcherTransfer>) -> io::Result<()> {
        let floor = self.floor;
        let group = self.group;
        let door = group.room_door.point;
        let room = floor.room_region(group.room.point, |_| true);
        let Some((inside, hall)) = CARDINAL.into_iter().find_map(|(dx, dy)| {
            let inside = offset(door, (dx, dy));
            let hall = offset(door, (-dx, -dy));
            (room.contains(&inside)
                && !room.contains(&hall)
                && floor.cell(hall).is_some_and(FloorCellKind::walkable))
            .then_some((inside, hall))
        }) else {
            return Ok(());
        };
        let panels: Vec<_> = group
            .privacy
            .iter()
            .flat_map(|fit| &fit.edges)
            .map(|[a, b]| ordered(a.point, b.point))
            .collect();
        let mut cells = room.clone();
        cells.extend([door, hall]);
        self.points(
            "room",
            if group.prep.is_some() {
                "Full"
            } else {
                "Compact"
            },
            door,
            hall,
        )?;
        for &p in &cells {
            let kind = if p == door {
                "Door"
            } else if p == hall {
                "Hall"
            } else {
                "Exam"
            };
            self.points("cell", kind, p, p)?;
        }
        for edge in &floor.edges {
            if (cells.contains(&edge.a) || cells.contains(&edge.b))
                && !panels.contains(&ordered(edge.a, edge.b))
            {
                let label = match edge.kind {
                    FloorEdgeKind::Wall => "Wall",
                    FloorEdgeKind::Window => "Window",
                    FloorEdgeKind::Door { .. } => "Door",
                };
                self.points("edge", label, edge.a, edge.b)?;
            }
        }
        for &[a, b] in &panels {
            self.points("panel", "Privacy", a, b)?;
        }
        let mut free = cells.clone();
        for slot in floor.props.iter().filter(|s| cells.contains(&s.point)) {
            let label = group
                .fixtures()
                .find(|f| f.at.point == slot.point)
                .map_or_else(|| format!("{:?}", slot.role), |f| format!("{:?}", f.kind));
            self.points("fixture", &label, slot.point, slot.point)?;
            free.remove(&slot.point);
        }
        let mut uses: Vec<_> = group
            .fixtures()
            .map(|f| (format!("{:?}", f.kind), f.at.point, f.working.point))
            .collect();
        if let Some(cot) = group.cot
            && let Some(slot) = floor
                .props
                .iter()
                .find(|s| s.point == cot.point && s.role == PropRole::Cot)
        {
            let facing = CARDINAL[usize::from(slot.facing)];
            for point in std::iter::once(slot.point).chain(floor.clinical_bed_foot(slot.point)) {
                uses.push(("Cot".into(), point, offset(point, facing)));
            }
        }
        if let Some(chair) = group
            .consultation
            .and_then(|consultation| consultation.chair)
            && let Some(slot) = floor.props.iter().find(|s| s.point == chair.point)
        {
            uses.push((
                "Consultation chair".into(),
                slot.point,
                offset(slot.point, CARDINAL[usize::from(slot.facing)]),
            ));
        }
        let routes = paths(floor, &free, hall);
        for (label, fixture, approach) in uses {
            if !routes.contains_key(&approach) {
                self.points("unreached", &label, fixture, approach)?;
                continue;
            }
            self.points("use", &label, fixture, approach)?;
            let mut p = approach;
            let mut distance = 0;
            while p != hall {
                self.points("route", &label, routes[&p], p)?;
                p = routes[&p];
                distance += 1;
            }
            self.row(
                "distance",
                &label,
                center(approach),
                [f64::from(distance), 0.],
            )?;
        }
        if let Some(transfer) = transfer.filter(|_| floor.level == 0) {
            let reserved: BTreeSet<_> = transfer
                .steps
                .iter()
                .flat_map(|step| {
                    step.swept_cells()
                        .iter()
                        .chain(step.footprint_cells())
                        .chain(&step.operator_path)
                        .chain(step.controls.iter().flatten())
                })
                .copied()
                .filter(|p| cells.contains(p))
                .collect();
            for p in reserved {
                self.points("reserve", "Stretcher", p, p)?;
            }
        }
        let targets: Vec<_> = group.cot.map_or_else(
            || vec![group.records.working.point],
            |cot| {
                std::iter::once(cot.point)
                    .chain(floor.clinical_bed_foot(cot.point))
                    .collect()
            },
        );
        let lateral = [f64::from(door.y - inside.y), f64::from(inside.x - door.x)];
        let public = center(hall);
        for offset in [-0.24, 0., 0.24] {
            let from = std::array::from_fn(|axis| public[axis] + offset * lateral[axis]);
            for &target in &targets {
                let to = center(target);
                if visible_without_screen(floor, &cells, &panels, hall, from, to) {
                    let blocked = panels.iter().any(|&edge| crosses(from, to, edge));
                    self.row(
                        "sight",
                        if blocked { "Blocked" } else { "Visible" },
                        from,
                        to,
                    )?;
                }
            }
        }
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [seed, version, address @ ..] = args.as_slice() else {
        return Err("usage: clinical_privacy_plan SEED VERSION [CAMPUS_X CAMPUS_Y]".into());
    };
    let region = RegionalWorld::with_version(seed.parse()?, version.parse()?)
        .ok_or("unknown regional seed or version")?;
    let campuses = region.medical_campuses();
    let campus = match address {
        [] => campuses.first(),
        [x, y] => {
            let id = Point::new(x.parse()?, y.parse()?);
            campuses.iter().find(|c| c.entrance == id)
        }
        _ => return Err("expected a signed campus entrance x/y pair".into()),
    }
    .ok_or("address has no generated medical campus")?;
    let plan = campus
        .building()
        .resolved_storeys
        .as_ref()
        .ok_or("missing floor plan")?;
    let transfer = region.medical_stretcher_transfer_at(campus.entrance);
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "record\tseed\tgenerator\tcampus_x\tcampus_y\tlevel\troom_x\troom_y\tlabel\tx\ty\tto_x\tto_y"
    )?;
    for group in region.medical_exam_workgroups(campus.entrance) {
        let floor = plan
            .floor(group.room.level)
            .ok_or("missing examination floor")?;
        Sheet {
            out: &mut out,
            seed: region.seed(),
            version: region.version(),
            campus: campus.entrance,
            floor,
            group,
        }
        .export(transfer)?;
    }
    out.flush()?;
    Ok(())
}
