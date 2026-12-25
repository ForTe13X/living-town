//! Connect a fitted ambulance berth to an existing grade examination cot.
mod motion;

use super::{
    MedicalCampus, MedicalEmergencyCourt, MedicalEmergencySurface, RegionalWorld,
    approaches::adjacent, buildable,
};
use crate::{
    Point, PropRole, RoomKind,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};
use motion::{HEADINGS, Pose, shift};
use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

const MAX_LINKS: usize = 96;
const WALK_MARGIN: i32 = 2;
const CONTACT_REACH: u32 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MedicalStretcherAction {
    Start,
    Advance,
    Reverse,
    PivotLeft,
    PivotRight,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalStretcherStep {
    pub at: Point,
    /// Clockwise quarter-turns from north.
    pub heading: u8,
    pub action: MedicalStretcherAction,
    /// Doors which must clear all or part of this link.
    pub doors: Vec<Point>,
    /// [Departure contact, arrival contact]. A pivot keeps its contact stationary.
    pub controls: Vec<[Point; 2]>,
    /// The ordinary repositioning walk from the previous contact, inclusive.
    /// The body remains at the previous resting pose during this walk.
    pub operator_path: Vec<Point>,
    footprint: [Point; 3],
    swept: Vec<Point>,
}

impl MedicalStretcherStep {
    pub fn footprint_cells(&self) -> &[Point; 3] {
        &self.footprint
    }

    pub fn swept_cells(&self) -> &[Point] {
        &self.swept
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalStretcherTransfer {
    pub bay: u8,
    pub staging: Point,
    pub start_control: Point,
    pub entry: Point,
    pub room_door: Point,
    pub cot: Point,
    pub foot: Point,
    pub bedside: Point,
    pub steps: Vec<MedicalStretcherStep>,
    pavement: Vec<Point>,
}

impl MedicalStretcherTransfer {
    pub fn new_pavement(&self) -> &[Point] {
        &self.pavement
    }

    /// The operator can reach the incident contacts without moving the resting body.
    pub fn contacts_at(&self, i: usize) -> Vec<Point> {
        let Some(step) = self.steps.get(i) else {
            return Vec::new();
        };
        let mut contacts: BTreeSet<_> = step.controls.iter().map(|pair| pair[1]).collect();
        if i == 0 {
            contacts.insert(self.start_control);
        }
        if let Some(next) = self.steps.get(i + 1) {
            contacts.extend(next.controls.iter().map(|pair| pair[0]));
        }
        contacts.into_iter().collect()
    }
}

pub(super) fn fit(
    world: &RegionalWorld,
    campus: &MedicalCampus,
    court: &MedicalEmergencyCourt,
) -> Option<MedicalStretcherTransfer> {
    let floor = campus.building().resolved_storeys.as_ref()?.floor(0)?;
    let reserved: BTreeSet<_> = campus
        .approaches
        .iter()
        .filter(|a| a.door != court.door)
        .flat_map(|a| a.points.iter().copied())
        .chain(
            campus
                .parking
                .iter()
                .flat_map(|p| p.walk_to_entrance.iter().copied()),
        )
        .collect();
    let outdoor: BTreeMap<_, _> = court
        .canopy
        .cells()
        .chain(court.walk_to_door.iter().copied().flat_map(|p| {
            (-WALK_MARGIN..=WALK_MARGIN).flat_map(move |x| {
                (-WALK_MARGIN..=WALK_MARGIN).map(move |y| Point::new(p.x + x, p.y + y))
            })
        }))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|&p| {
            floor.cell(p).is_none()
                && !campus.blocks_ground(p)
                && !reserved.contains(&p)
                && court.surface_at(p).is_none_or(|surface| {
                    matches!(
                        surface,
                        MedicalEmergencySurface::Canopy
                            | MedicalEmergencySurface::Staging
                            | MedicalEmergencySurface::Walk
                    )
                })
        })
        .filter_map(|p| buildable(world, p).map(|height| (p, height)))
        .collect();
    let blocked_doors = campus
        .approaches
        .iter()
        .filter(|a| a.door != court.door)
        .map(|a| a.door)
        .collect();
    let ground = Clearance {
        campus,
        floor,
        outdoor,
        blocked_doors,
    };
    let goals = ground.goals();
    let (end, links) = search(court, &ground, &goals)?;
    let goal = goals[&end.pose];
    let mut current = end;
    let mut steps = Vec::new();
    let (bay, starting) = loop {
        match &links[&current] {
            Arrival::Origin(bay) => {
                steps.push(ground.step(
                    current.pose,
                    MedicalStretcherAction::Start,
                    current.pose.footprint().to_vec(),
                    Vec::new(),
                    vec![current.control],
                )?);
                break (*bay, current);
            }
            Arrival::From(previous, step) => {
                steps.push(step.clone());
                current = *previous;
            }
        }
    };
    steps.reverse();
    let exam = floor.room_region(goal.cot, |_| true);
    let room_door = steps.windows(2).rev().find_map(|pair| {
        let door = pair[0].at;
        (floor.cell(door) == Some(FloorCellKind::Door) && exam.contains(&pair[1].at))
            .then_some(door)
    })?;
    if !steps.iter().any(|s| s.at == court.door) {
        return None;
    }
    let pavement = steps
        .iter()
        .flat_map(|s| s.swept_cells().iter().chain(&s.operator_path))
        .chain(steps.iter().flat_map(|s| s.controls.iter().flatten()))
        .copied()
        .filter(|p| ground.outdoor.contains_key(p) && !campus.paved.contains(p))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    Some(MedicalStretcherTransfer {
        bay,
        staging: starting.pose.at,
        start_control: starting.control,
        entry: court.door,
        room_door,
        cot: goal.cot,
        foot: goal.foot,
        bedside: end.pose.at,
        steps,
        pavement,
    })
}

struct Clearance<'a> {
    campus: &'a MedicalCampus,
    floor: &'a FloorPlan,
    outdoor: BTreeMap<Point, u16>,
    blocked_doors: BTreeSet<Point>,
}

#[derive(Clone, Copy)]
struct Goal {
    cot: Point,
    foot: Point,
}

impl Clearance<'_> {
    fn allows(&self, p: Point) -> bool {
        match self.floor.cell(p) {
            None => self.outdoor.contains_key(&p),
            Some(FloorCellKind::Door) => {
                !self.blocked_doors.contains(&p)
                    && adjacent(p)
                        .into_iter()
                        .all(|neighbor| match self.floor.cell(neighbor) {
                            Some(FloorCellKind::Room(kind)) => clinical_route_room(kind),
                            _ => true,
                        })
            }
            Some(FloorCellKind::Room(kind)) => {
                clinical_route_room(kind) && !self.campus.blocks_ground(p)
            }
            _ => false,
        }
    }

    fn goals(&self) -> BTreeMap<Pose, Goal> {
        let exam = Some(FloorCellKind::Room(RoomKind::Examination));
        let mut goals = BTreeMap::new();
        for cot in &self.floor.props {
            if cot.role != PropRole::Cot || self.floor.cell(cot.point) != exam {
                continue;
            }
            let Some(foot) = self.floor.clinical_bed_foot(cot.point) else {
                continue;
            };
            let side = HEADINGS[usize::from(cot.facing)];
            for at in [shift(cot.point, side, 1), shift(foot, side, 1)] {
                for (heading, dir) in HEADINGS.into_iter().enumerate() {
                    if shift(cot.point, dir, 1) != foot && shift(foot, dir, 1) != cot.point {
                        continue;
                    }
                    let pose = Pose {
                        at,
                        heading: heading as u8,
                    };
                    if pose
                        .footprint()
                        .into_iter()
                        .all(|p| self.floor.cell(p) == exam && self.allows(p))
                    {
                        goals.insert(
                            pose,
                            Goal {
                                cot: cot.point,
                                foot,
                            },
                        );
                    }
                }
            }
        }
        goals
    }

    fn doors(&self, swept: &[Point]) -> Option<Vec<Point>> {
        let mut doors = BTreeSet::new();
        let mut low = u16::MAX;
        let mut high = 0;
        for &point in swept {
            if !self.allows(point) {
                return None;
            }
            if let Some(&height) = self.outdoor.get(&point) {
                low = low.min(height);
                high = high.max(height);
                if high - low > 1 {
                    return None;
                }
            }
            if self.floor.cell(point) == Some(FloorCellKind::Door) {
                doors.insert(point);
            }
            for next in adjacent(point)
                .into_iter()
                .filter(|p| *p > point && swept.contains(p))
            {
                match self.floor.edge_between(point, next).map(|e| e.kind) {
                    Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => return None,
                    Some(FloorEdgeKind::Door { anchor }) => {
                        doors.insert(anchor);
                    }
                    None => (),
                }
            }
        }
        Some(doors.into_iter().collect())
    }

    fn operator_step(&self, from: Point, to: Point) -> bool {
        self.allows(to)
            && !matches!(
                self.floor.edge_between(from, to).map(|e| e.kind),
                Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)
            )
            && self
                .outdoor
                .get(&from)
                .zip(self.outdoor.get(&to))
                .is_none_or(|(a, b)| a.abs_diff(*b) <= 1)
    }

    fn operator_walk(&self, from: Point, to: Point, pose: Pose) -> Option<Vec<Point>> {
        if from == to {
            return Some(vec![from]);
        }
        let parked = pose.footprint();
        let mut seen = BTreeMap::from([(from, from)]);
        let mut queue = VecDeque::from([from]);
        while let Some(p) = queue.pop_front() {
            for next in adjacent(p) {
                if next.x.abs_diff(pose.at.x) + next.y.abs_diff(pose.at.y) > CONTACT_REACH
                    || parked.contains(&next)
                    || seen.contains_key(&next)
                    || !self.operator_step(p, next)
                {
                    continue;
                }
                seen.insert(next, p);
                if next == to {
                    let mut path = vec![to];
                    while *path.last()? != from {
                        path.push(seen[path.last()?]);
                    }
                    path.reverse();
                    return Some(path);
                }
                queue.push_back(next);
            }
        }
        None
    }

    fn step(
        &self,
        pose: Pose,
        action: MedicalStretcherAction,
        swept: Vec<Point>,
        controls: Vec<[Point; 2]>,
        operator_path: Vec<Point>,
    ) -> Option<MedicalStretcherStep> {
        Some(MedicalStretcherStep {
            at: pose.at,
            heading: pose.heading,
            action,
            doors: self.doors(&swept)?,
            controls,
            operator_path,
            footprint: pose.footprint(),
            swept,
        })
    }
}

fn clinical_route_room(kind: RoomKind) -> bool {
    matches!(
        kind,
        RoomKind::Circulation | RoomKind::Examination | RoomKind::Nursing
    )
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct State {
    pose: Pose,
    control: Point,
}

enum Arrival {
    Origin(u8),
    From(State, MedicalStretcherStep),
}

fn search(
    court: &MedicalEmergencyCourt,
    ground: &Clearance<'_>,
    goals: &BTreeMap<Pose, Goal>,
) -> Option<(State, BTreeMap<State, Arrival>)> {
    use MedicalStretcherAction::{Advance, PivotLeft, PivotRight, Reverse};
    if goals.is_empty() {
        return None;
    }
    let mut seen = BTreeMap::new();
    let mut queue = VecDeque::new();
    for bay in court.bays.iter().filter(|b| b.parked) {
        for heading in 0..4 {
            let pose = Pose {
                at: bay.staging,
                heading,
            };
            let control = pose.rear();
            if ground.doors(&pose.footprint()).is_some() && ground.allows(control) {
                let initial = State { pose, control };
                seen.insert(initial, Arrival::Origin(bay.id));
                queue.push_back((initial, 0));
            }
        }
    }
    while let Some((state, length)) = queue.pop_front() {
        if goals.contains_key(&state.pose) {
            return Some((state, seen));
        }
        if length == MAX_LINKS {
            continue;
        }
        for action in [Advance, Reverse, PivotLeft, PivotRight] {
            let next = state.pose.moved(action);
            let swept = state.pose.swept_to(next);
            let Some(doors) = ground.doors(&swept) else {
                continue;
            };
            for pair in state.pose.control_pairs(next) {
                let [from, to] = pair;
                if !ground.allows(from)
                    || (from != to && !ground.operator_step(from, to))
                    || (from == to && swept.contains(&from))
                    || state.pose.footprint().contains(&from)
                    || next.footprint().contains(&to)
                {
                    continue;
                }
                let dest = State {
                    pose: next,
                    control: to,
                };
                let Entry::Vacant(slot) = seen.entry(dest) else {
                    continue;
                };
                let Some(operator_path) = ground.operator_walk(state.control, from, state.pose)
                else {
                    continue;
                };
                let step = MedicalStretcherStep {
                    at: next.at,
                    heading: next.heading,
                    action,
                    doors: doors.clone(),
                    controls: vec![pair],
                    operator_path,
                    footprint: next.footprint(),
                    swept: swept.clone(),
                };
                slot.insert(Arrival::From(state, step));
                queue.push_back((dest, length + 1));
            }
        }
    }
    None
}
