//! Fit complete working groups to already addressed hospital examination rooms.
use super::{MedicalCampus, approaches::adjacent};
use crate::{
    Point, PropRole, PropSlot, RoomKind,
    storeys::{FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan, StoreyPosition},
};

mod privacy;
pub use privacy::{MedicalExamConsultation, MedicalExamPrivacy};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, VecDeque},
};

const DIRECTIONS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const EXAM: FloorCellKind = FloorCellKind::Room(RoomKind::Examination);

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MedicalExamFixtureKind {
    Wash,
    SterilePrep,
    WashPrep,
    Records,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalExamFixture {
    pub at: StoreyPosition,
    pub working: StoreyPosition,
    /// Clockwise from north, toward the working square.
    pub facing: u8,
    /// The existing floor collision and stock role.
    pub role: PropRole,
    pub kind: MedicalExamFixtureKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MedicalExamWallFixtureKind {
    Cabinet,
    Chart,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalExamWallFixture {
    pub wall: StoreyPosition,
    /// Room square on the signed mounting face, immediately in front of the wall.
    pub inside: StoreyPosition,
    pub facing: u8,
    /// Height of the mounting center above the signed floor.
    pub mount_height_cm: u16,
    pub kind: MedicalExamWallFixtureKind,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalExamWorkgroup {
    pub room: StoreyPosition,
    pub room_door: StoreyPosition,
    pub cot: Option<StoreyPosition>,
    pub wash: MedicalExamFixture,
    pub prep: Option<MedicalExamFixture>,
    pub records: MedicalExamFixture,
    pub cabinet: MedicalExamWallFixture,
    pub chart: Option<MedicalExamWallFixture>,
    pub privacy: Option<MedicalExamPrivacy>,
    pub consultation: Option<MedicalExamConsultation>,
}

impl MedicalExamWorkgroup {
    pub fn fixtures(&self) -> impl Iterator<Item = &MedicalExamFixture> {
        std::iter::once(&self.wash)
            .chain(self.prep.iter())
            .chain(std::iter::once(&self.records))
    }

    pub fn wall_fixtures(&self) -> impl Iterator<Item = &MedicalExamWallFixture> {
        std::iter::once(&self.cabinet).chain(self.chart.iter())
    }
}

pub(super) fn fit(campus: &mut MedicalCampus, partitions: bool) -> Vec<MedicalExamWorkgroup> {
    let mut protected = BTreeSet::new();
    if let Some(transfer) = campus
        .emergency
        .as_ref()
        .and_then(|court| court.transfer.as_ref())
    {
        protected.extend(transfer.steps.iter().flat_map(|step| {
            step.swept_cells()
                .iter()
                .chain(step.footprint_cells())
                .chain(&step.operator_path)
                .chain(step.controls.iter().flatten())
                .copied()
                .map(|p| at(p, 0))
        }));
        protected.extend([transfer.entry, transfer.room_door, transfer.bedside].map(|p| at(p, 0)));
    }
    let Some(levels) = &mut campus.plan.resolved_storeys else {
        return Vec::new();
    };
    for flight in &levels.stairs {
        protected.extend([flight.lower, flight.upper]);
        protected.extend(flight.treads.map(|p| at(p, flight.upper.level)));
    }
    let mut groups = Vec::new();
    for floor in &mut levels.floors {
        let mut pending: BTreeSet<_> = floor
            .cells
            .iter()
            .filter_map(|cell| (cell.kind == EXAM).then_some(cell.point))
            .collect();
        let mut props: BTreeMap<_, _> = floor.props.iter().map(|&p| (p.point, p)).collect();
        let keeping: BTreeSet<_> = protected
            .iter()
            .filter_map(|p| (p.level == floor.level).then_some(p.point))
            .collect();
        while let Some(anchor) = pending.pop_first() {
            let cells = floor.room_region(anchor, |_| true);
            pending.retain(|p| !cells.contains(p));
            let Some(mut group) =
                Room::new(floor, &props, &cells, &keeping).and_then(|room| room.fit(anchor))
            else {
                continue;
            };
            for fixture in group.fixtures() {
                props.insert(
                    fixture.at.point,
                    PropSlot {
                        point: fixture.at.point,
                        role: fixture.role,
                        facing: fixture.facing,
                    },
                );
            }
            if partitions {
                let (screen, consultation) = privacy::fit(floor, &props, &cells, &keeping, &group);
                if let Some(screen) = &screen {
                    floor.edges.extend(
                        screen
                            .edges
                            .iter()
                            .map(|[a, b]| FloorEdge::new(a.point, b.point, FloorEdgeKind::Wall)),
                    );
                    floor.edges.sort_unstable();
                }
                group.privacy = screen;
                group.consultation = Some(consultation);
            }
            groups.push(group);
        }
        floor.props = props.into_values().collect();
        if floor.level == 0 {
            // Preserve the independently reserved exterior obstacles as well.
            campus
                .obstructions
                .extend(floor.props.iter().map(|slot| slot.point));
            campus.plan.props = floor.props.clone();
        }
    }
    groups.sort_unstable_by_key(|group| group.room);
    groups
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Face {
    inside: Point,
    facing: u8,
}

impl Face {
    fn wall(self) -> Point {
        step(self.inside, self.facing, -1)
    }

    fn mounted(self, level: i8, kind: MedicalExamWallFixtureKind) -> MedicalExamWallFixture {
        MedicalExamWallFixture {
            wall: at(self.wall(), level),
            inside: at(self.inside, level),
            facing: self.facing,
            mount_height_cm: match kind {
                MedicalExamWallFixtureKind::Cabinet => 161,
                MedicalExamWallFixtureKind::Chart => 147,
            },
            kind,
        }
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    face: Face,
    working: Point,
    role: PropRole,
    penalty: u8,
}

impl Candidate {
    fn fixture(self, level: i8, kind: MedicalExamFixtureKind) -> MedicalExamFixture {
        MedicalExamFixture {
            at: at(self.face.inside, level),
            working: at(self.working, level),
            facing: self.face.facing,
            role: self.role,
            kind,
        }
    }
}

struct Room<'a> {
    floor: &'a FloorPlan,
    props: &'a BTreeMap<Point, PropSlot>,
    cells: &'a BTreeSet<Point>,
    origin: Point,
    door: Point,
    solids: BTreeSet<Point>,
    preserve: BTreeSet<Point>,
    reserve: BTreeSet<Point>,
    before: BTreeSet<Point>,
    cot: Option<Point>,
}

impl<'a> Room<'a> {
    fn new(
        floor: &'a FloorPlan,
        props: &'a BTreeMap<Point, PropSlot>,
        cells: &'a BTreeSet<Point>,
        reserved: &BTreeSet<Point>,
    ) -> Option<Self> {
        let thresholds: BTreeSet<_> = cells
            .iter()
            .flat_map(|&inside| {
                adjacent(inside).into_iter().filter_map(move |door| {
                    (floor.cell(door) == Some(FloorCellKind::Door)).then_some((door, inside))
                })
            })
            .collect();
        let (door, origin) = *thresholds.first()?;
        let solids: BTreeSet<_> = cells
            .iter()
            .filter(|p| props.contains_key(p))
            .copied()
            .collect();
        let before = reachable(floor, cells, &solids, origin);
        let mut reserve: BTreeSet<_> = reserved.intersection(cells).copied().collect();
        for (door, inside) in thresholds {
            reserve.insert(inside);
            reserve.insert(Point::new(2 * inside.x - door.x, 2 * inside.y - door.y));
        }
        let mut preserve = reserve.clone();
        let mut cot = None;
        for (_, slot) in props.iter().filter(|(p, _)| cells.contains(p)) {
            if slot.role == PropRole::Lamp {
                continue;
            }
            preserve.insert(step(slot.point, slot.facing, 1));
            if slot.role == PropRole::Cot {
                cot.get_or_insert(slot.point);
                if let Some(foot) = floor.clinical_bed_foot(slot.point) {
                    preserve.insert(step(foot, slot.facing, 1));
                }
            }
        }
        Some(Self {
            floor,
            props,
            cells,
            origin,
            door,
            solids,
            preserve,
            reserve,
            before,
            cot,
        })
    }

    fn supports(&self, face: Face) -> bool {
        !self.reserve.contains(&face.inside)
            && self.floor.cell(face.wall()) == Some(FloorCellKind::Wall)
            && matches!(
                self.floor.cell(step(face.inside, face.facing, -2)),
                Some(FloorCellKind::Room(_))
            )
    }

    fn candidate(&self, face: Face, new_role: PropRole) -> Option<Candidate> {
        let working = step(face.inside, face.facing, 1);
        if self.preserve.contains(&face.inside)
            || self.reserve.contains(&working)
            || !self.cells.contains(&working)
            || self.solids.contains(&working)
        {
            return None;
        }
        let (penalty, role) = match self.props.get(&face.inside) {
            Some(slot) if slot.role == PropRole::Counter && slot.facing == face.facing => {
                (0, PropRole::Counter)
            }
            Some(slot) if slot.role == PropRole::Lamp => (1, new_role),
            None => (2, new_role),
            _ => return None,
        };
        Some(Candidate {
            face,
            working,
            role,
            penalty,
        })
    }

    fn fit(&self, anchor: Point) -> Option<MedicalExamWorkgroup> {
        let level = self.floor.level;
        let walls: Vec<_> = self
            .cells
            .iter()
            .flat_map(|&inside| (0..4).map(move |facing| Face { inside, facing }))
            .filter(|&face| self.supports(face))
            .collect();
        let wet: BTreeMap<_, _> = walls
            .iter()
            .filter_map(|&face| {
                self.candidate(face, PropRole::Counter)
                    .map(|candidate| (face, candidate))
            })
            .collect();
        let mut records: Vec<_> = walls
            .iter()
            .copied()
            .chain(self.props.iter().filter_map(|(&inside, slot)| {
                (self.cells.contains(&inside) && slot.role == PropRole::Counter).then_some(Face {
                    inside,
                    facing: slot.facing,
                })
            }))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|face| self.candidate(face, PropRole::Table))
            .collect();
        records.sort_unstable_by_key(|c| (c.penalty, c.face));
        let mut rows = Vec::new();
        for &wash in wet.values() {
            for tangent in [-1, 1] {
                let same_wall = Face {
                    inside: step(wash.face.inside, (wash.face.facing + 1) % 4, tangent),
                    ..wash.face
                };
                if let Some(&prep) = wet.get(&same_wall) {
                    rows.push((wash, Some(prep)));
                }
            }
            rows.push((wash, None));
        }
        rows.sort_unstable_by_key(|(wash, prep)| {
            (
                prep.is_none(),
                wash.penalty + prep.map_or(0, |c| c.penalty),
                wash.penalty,
                wash.face,
                prep.map(|c| c.face),
            )
        });
        for (wash, prep) in rows {
            for &records in &records {
                let components: Vec<_> = [Some(wash), prep, Some(records)]
                    .into_iter()
                    .flatten()
                    .collect();
                if !self.works(&components) {
                    continue;
                }
                let cabinet = wash
                    .face
                    .mounted(level, MedicalExamWallFixtureKind::Cabinet);
                let chart = walls
                    .iter()
                    .copied()
                    .filter(|face| face.wall() != wash.face.wall())
                    .min_by_key(|face| {
                        (
                            Reverse(face.inside == records.face.inside),
                            face.inside.x.abs_diff(records.face.inside.x)
                                + face.inside.y.abs_diff(records.face.inside.y),
                            *face,
                        )
                    })
                    .map(|face| face.mounted(level, MedicalExamWallFixtureKind::Chart));
                return Some(MedicalExamWorkgroup {
                    room: at(anchor, level),
                    room_door: at(self.door, level),
                    cot: self.cot.map(|p| at(p, level)),
                    wash: wash.fixture(
                        level,
                        if prep.is_some() {
                            MedicalExamFixtureKind::Wash
                        } else {
                            MedicalExamFixtureKind::WashPrep
                        },
                    ),
                    prep: prep.map(|p| p.fixture(level, MedicalExamFixtureKind::SterilePrep)),
                    records: records.fixture(level, MedicalExamFixtureKind::Records),
                    cabinet,
                    chart,
                    privacy: None,
                    consultation: None,
                });
            }
        }
        None
    }

    fn works(&self, fixtures: &[Candidate]) -> bool {
        let occupied: BTreeSet<_> = fixtures
            .iter()
            .map(|candidate| candidate.face.inside)
            .collect();
        let work: BTreeSet<_> = fixtures.iter().map(|candidate| candidate.working).collect();
        if occupied.len() != fixtures.len()
            || work.len() != fixtures.len()
            || !occupied.is_disjoint(&work)
        {
            return false;
        }
        let blocked: BTreeSet<_> = self.solids.union(&occupied).copied().collect();
        let after = reachable(self.floor, self.cells, &blocked, self.origin);
        work.is_subset(&after) && self.before.difference(&occupied).all(|p| after.contains(p))
    }
}

fn reachable(
    floor: &FloorPlan,
    cells: &BTreeSet<Point>,
    blocked: &BTreeSet<Point>,
    start: Point,
) -> BTreeSet<Point> {
    if blocked.contains(&start) {
        return BTreeSet::new();
    }
    let mut found = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        for next in adjacent(p) {
            if cells.contains(&next)
                && !blocked.contains(&next)
                && floor.edge_between(p, next).is_none()
                && found.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    found
}

fn at(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}

fn step(p: Point, facing: u8, n: i32) -> Point {
    let [x, y] = DIRECTIONS[usize::from(facing)];
    Point::new(p.x + n * x, p.y + n * y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storeys::FloorCell;

    #[test]
    fn isolated_opaque_mounts_admit_compact_group_and_keep_stocked_counter() {
        let cells: BTreeSet<_> = (0..5)
            .flat_map(|x| (0..5).map(move |y| Point::new(x, y)))
            .collect();
        let mut layout: BTreeMap<_, _> = cells.iter().map(|&p| (p, EXAM)).collect();
        layout.extend([
            (Point::new(2, -1), FloorCellKind::Door),
            (Point::new(-1, 2), FloorCellKind::Wall),
            (Point::new(-2, 2), FloorCellKind::Room(RoomKind::Nursing)),
            (Point::new(5, 3), FloorCellKind::Wall),
            (Point::new(6, 3), FloorCellKind::Room(RoomKind::Circulation)),
        ]);
        let original = PropSlot {
            point: Point::new(0, 2),
            role: PropRole::Counter,
            facing: 1,
        };
        let props = BTreeMap::from([(original.point, original)]);
        let floor = FloorPlan {
            level: 1,
            edges: Vec::new(),
            cells: layout
                .into_iter()
                .map(|(point, kind)| FloorCell { point, kind })
                .collect(),
            props: vec![original],
        };
        let empty = BTreeSet::new();
        let room = Room::new(&floor, &props, &cells, &empty).unwrap();
        let group = room.fit(Point::new(0, 0)).unwrap();
        assert_eq!(group.wash.kind, MedicalExamFixtureKind::WashPrep);
        assert!(group.prep.is_none());
        assert_eq!(group.wash.at, at(original.point, 1));
        assert_eq!(group.wash.facing, original.facing);
        assert_eq!(group.wash.role, PropRole::Counter);
        assert_eq!(group.records.at, at(Point::new(4, 3), 1));
        assert_eq!(group.records.working, at(Point::new(3, 3), 1));
        assert_eq!(group.cabinet.wall, at(Point::new(-1, 2), 1));

        let blocked = BTreeSet::from([Point::new(4, 3)]);
        assert!(
            Room::new(&floor, &props, &cells, &blocked)
                .unwrap()
                .fit(Point::new(0, 0))
                .is_none()
        );
    }
}
