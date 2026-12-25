//! A full-height lift shaft in the common, spare edge of an inpatient public spine.
use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use crate::{
    Point, RoomKind,
    regional::{MedicalCampus, RegionalWorld},
    storeys::{BuildingStoreys, FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
};

const DELTAS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const HALL: Cell = Cell::Room(RoomKind::Circulation);

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HospitalLiftLanding {
    pub level: i8,
    /// Clear, public approaching cell outside the door plane.
    pub landing: Point,
    /// The opening's inside boundary tile on the selected entrance lane.
    pub door: Point,
    /// The car position one cell deeper on that lane.
    pub cab: Point,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HospitalLift {
    pub hospital: Point,
    /// Gate-side pair first, then the middle and the rear pair.
    pub shaft: [Point; 6],
    pub mouth: [Point; 2],
    /// Clockwise from north, from the car toward the hall.
    pub facing: u8,
    pub landings: Vec<HospitalLiftLanding>,
}

impl HospitalLift {
    pub fn contains(&self, point: Point) -> bool {
        self.shaft.contains(&point)
    }

    pub fn landing(&self, level: i8) -> Option<&HospitalLiftLanding> {
        self.landings.iter().find(|landing| landing.level == level)
    }
}

impl RegionalWorld {
    pub fn hospital_lift(&self, hospital: Point) -> Option<&HospitalLift> {
        self.medical_campuses()
            .iter()
            .find(|campus| campus.entrance == hospital)?
            .lift()
    }

    pub fn hospital_lifts(&self) -> impl Iterator<Item = &HospitalLift> {
        self.medical_campuses()
            .iter()
            .filter_map(MedicalCampus::lift)
    }

    pub fn hospital_lift_at(&self, point: Point) -> Option<&HospitalLift> {
        self.hospital_lifts().find(|lift| {
            lift.contains(point)
                || lift
                    .mouth
                    .iter()
                    .any(|&mouth| step(mouth, lift.facing) == point)
        })
    }

    pub(in crate::regional) fn fit_hospital_lifts(&mut self) {
        for campus in &mut self.medical_campuses {
            let Some(lift) = fit(campus) else {
                continue;
            };
            let plan = campus.building_mut();
            let Some(floor_stack) = plan.resolved_storeys.as_deref_mut() else {
                continue;
            };
            for floor in &mut floor_stack.floors {
                for slot in &mut floor.cells {
                    if lift.contains(slot.point) {
                        slot.kind = Cell::Opening;
                    }
                }
            }
            plan.room_tiles.retain(|(point, _)| !lift.contains(*point));
            campus.lift = Some(lift);
        }
    }
}

fn fit(campus: &MedicalCampus) -> Option<HospitalLift> {
    let plan = campus.building();
    let storeys = plan.resolved_storeys.as_deref()?;
    let top = storeys.floors.last()?;
    if top.level < 1
        || !storeys
            .floors
            .iter()
            .map(|f| usize::try_from(f.level).ok())
            .eq((0..storeys.floors.len()).map(Some))
    {
        return None;
    }
    let [dx, dy] = campus.inward;
    let depth = |point: Point| (point.x - plan.id.x) * dx + (point.y - plan.id.y) * dy;
    let at = |x, y| Point::new(plan.id.x + dy * x + dx * y, plan.id.y - dx * x + dy * y);
    let top_stair = storeys
        .stairs
        .iter()
        .find(|flight| flight.upper.level == top.level)?
        .upper
        .point;
    let target = depth(top_stair) + 2;
    let mut depths: Vec<_> = top
        .cells
        .iter()
        .filter(|cell| cell.kind == HALL)
        .map(|cell| depth(cell.point))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    depths.sort_unstable_by_key(|&y| (y.abs_diff(target), y));
    let survey: Vec<_> = storeys
        .floors
        .iter()
        .map(|floor| FloorSurvey::new(plan.door, storeys, floor))
        .collect::<Option<_>>()?;
    for y in depths {
        for left in [1, -2] {
            let bypass = if left == 1 { [-1, 0] } else { [0, 1] };
            for direction in [-1, 1] {
                let mouth_y = if direction < 0 { y } else { y + 2 };
                let facing = DELTAS
                    .iter()
                    .position(|&v| v == (dx * direction, dy * direction))?
                    as u8;
                let shaft = std::array::from_fn(|i| {
                    at(left + (i % 2) as i32, mouth_y - direction * (i / 2) as i32)
                });
                let mouth = [shaft[0], shaft[1]];
                let apron = mouth.map(|p| step(p, facing));
                let passage = (y.min(mouth_y + direction)..=(y + 2).max(mouth_y + direction))
                    .flat_map(|z| bypass.map(|x| at(x, z)))
                    .collect::<Vec<_>>();
                if !survey
                    .iter()
                    .all(|floor| floor.admits(&shaft, &apron, &passage))
                {
                    continue;
                }
                let lane = usize::from(left < 0);
                let landings = survey
                    .iter()
                    .map(|floor| HospitalLiftLanding {
                        level: floor.floor.level,
                        landing: apron[lane],
                        door: mouth[lane],
                        cab: shaft[2 + lane],
                    })
                    .collect();
                return Some(HospitalLift {
                    hospital: plan.id,
                    shaft,
                    mouth,
                    facing,
                    landings,
                });
            }
        }
    }
    None
}

struct FloorSurvey<'a> {
    floor: &'a FloorPlan,
    root: Point,
    bodies: BTreeSet<Point>,
    keep: BTreeSet<Point>,
    baseline: BTreeMap<Point, u32>,
}

impl<'a> FloorSurvey<'a> {
    fn new(main_door: Point, stack: &BuildingStoreys, floor: &'a FloorPlan) -> Option<Self> {
        let root = if floor.level == 0 {
            main_door
        } else {
            stack
                .stairs
                .iter()
                .find(|s| s.upper.level == floor.level)?
                .upper
                .point
        };
        let bodies = floor
            .props
            .iter()
            .map(|prop| prop.point)
            .collect::<BTreeSet<_>>();
        let mut keep: BTreeSet<_> = floor
            .props
            .iter()
            .map(|prop| step(prop.point, prop.facing))
            .collect();
        for cell in floor.cells.iter().filter(|cell| cell.kind == Cell::Door) {
            keep.insert(cell.point);
            keep.extend(neighbors(cell.point));
        }
        for edge in &floor.edges {
            if let Edge::Door { anchor } = edge.kind {
                keep.extend([edge.a, edge.b, anchor]);
            }
        }
        for flight in &stack.stairs {
            if [flight.lower.level, flight.upper.level].contains(&floor.level) {
                keep.extend(flight.treads);
            }
            keep.extend(
                [flight.lower, flight.upper]
                    .iter()
                    .filter_map(|at| (at.level == floor.level).then_some(at.point)),
            );
        }
        keep.insert(root);
        let baseline = distances(floor, root, &bodies, &[]);
        if baseline.is_empty() {
            return None;
        }
        Some(Self {
            floor,
            root,
            bodies,
            keep,
            baseline,
        })
    }

    fn admits(&self, shaft: &[Point; 6], apron: &[Point; 2], passage: &[Point]) -> bool {
        let clear_hall = |point| {
            self.floor.cell(point) == Some(HALL)
                && self.baseline.contains_key(&point)
                && !self.bodies.contains(&point)
        };
        if !shaft
            .iter()
            .chain(apron)
            .copied()
            .all(|p| clear_hall(p) && !self.keep.contains(&p))
            || !passage.iter().copied().all(clear_hall)
        {
            return false;
        }
        let after = distances(self.floor, self.root, &self.bodies, shaft);
        // Require every old room and public aisle to remain connected, and
        // retain distance to the actual doorways, fixture contacts and stairs.
        after.len() + shaft.len() == self.baseline.len()
            && self
                .keep
                .iter()
                .all(|p| self.baseline.get(p) == after.get(p))
    }
}

fn distances(
    floor: &FloorPlan,
    root: Point,
    bodies: &BTreeSet<Point>,
    reserve: &[Point],
) -> BTreeMap<Point, u32> {
    let clear = |p| {
        floor.cell(p).is_some_and(Cell::walkable) && !bodies.contains(&p) && !reserve.contains(&p)
    };
    if !clear(root) {
        return BTreeMap::new();
    }
    let mut distances = BTreeMap::from([(root, 0)]);
    let mut queue = VecDeque::from([(root, 0)]);
    while let Some((p, count)) = queue.pop_front() {
        for next in neighbors(p).filter(|&q| {
            clear(q)
                && floor
                    .edge_between(p, q)
                    .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
        }) {
            if let Entry::Vacant(entry) = distances.entry(next) {
                entry.insert(count + 1);
                queue.push_back((next, count + 1));
            }
        }
    }
    distances
}

fn neighbors(p: Point) -> impl Iterator<Item = Point> {
    (0..4).map(move |side| step(p, side))
}

fn step(p: Point, facing: u8) -> Point {
    let (dx, dy) = DELTAS[usize::from(facing)];
    Point::new(p.x + dx, p.y + dy)
}
