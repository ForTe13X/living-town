//! Two public auditoriums share a lobby and concessions. Paired projection
//! booths look into the double-height halls from the top of a staff stair.
use std::collections::BTreeMap;

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{
        BuildingStoreys, FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan,
        StairFlight, StoreyPosition,
    },
};

const PROGRAM: u64 = 0x731d_5110_3ef8_54ab;
const DIRS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const BANK: [i32; 7] = [-5, -2, -1, 0, 1, 2, 5];

#[derive(Clone, Copy)]
struct Site {
    entrance: Point,
    inward: [i32; 2],
}

impl Site {
    fn at(self, x: i32, y: i32) -> Point {
        let [dx, dy] = self.inward;
        Point::new(
            self.entrance.x + dy * x + dx * y,
            self.entrance.y - dx * x + dy * y,
        )
    }

    fn pos(self, x: i32, y: i32, level: i8) -> StoreyPosition {
        StoreyPosition {
            point: self.at(x, y),
            level,
        }
    }
}

struct Plate {
    site: Site,
    cells: BTreeMap<Point, FloorCellKind>,
    props: Vec<PropSlot>,
    edges: Vec<FloorEdge>,
}

impl Plate {
    fn new(site: Site) -> Self {
        Self {
            site,
            cells: BTreeMap::new(),
            props: vec![],
            edges: vec![],
        }
    }

    fn cell(&mut self, x: i32, y: i32, kind: FloorCellKind) {
        self.cells.insert(self.site.at(x, y), kind);
    }

    fn fill(&mut self, [x0, y0, x1, y1]: [i32; 4], kind: FloorCellKind) {
        for x in x0..=x1 {
            for y in y0..=y1 {
                self.cell(x, y, kind);
            }
        }
    }

    fn enclosed(&mut self, [x0, y0, x1, y1]: [i32; 4], role: RoomKind, door: [i32; 2]) {
        self.fill([x0, y0, x1, y1], FloorCellKind::Wall);
        self.fill([x0 + 1, y0 + 1, x1 - 1, y1 - 1], FloorCellKind::Room(role));
        self.cell(door[0], door[1], FloorCellKind::Door);
    }

    fn prop(&mut self, x: i32, y: i32, role: PropRole, local: [i32; 2]) {
        let p = self.site.at(x, y);
        let to = self.site.at(x + local[0], y + local[1]);
        let facing = DIRS
            .iter()
            .position(|v| *v == [to.x - p.x, to.y - p.y])
            .unwrap_or(0) as u8;
        self.props.push(PropSlot {
            point: p,
            role,
            facing,
        });
    }

    fn finish(mut self, level: i8) -> FloorPlan {
        self.props.sort_unstable_by_key(|p| p.point);
        self.edges.sort_unstable();
        FloorPlan {
            level,
            cells: self
                .cells
                .into_iter()
                .map(|(point, kind)| FloorCell { point, kind })
                .collect(),
            props: self.props,
            edges: self.edges,
        }
    }
}

fn grade(site: Site, roll: u64) -> FloorPlan {
    use FloorCellKind::{Door, Room, Wall};
    use PropRole::*;
    use RoomKind::*;
    let mut p = Plate::new(site);
    p.fill([-12, 0, 12, 26], Wall);
    p.fill([-11, 1, 11, 9], Room(Reading));
    // Flip the concession and washrooms without interrupting the common lobby.
    let kitchen = if roll & 1 == 0 { 1 } else { -1 };
    for side in [-1, 1] {
        let role = if side == kitchen { Kitchen } else { Bath };
        let (l, r) = if side < 0 { (-12, -5) } else { (5, 12) };
        p.enclosed([l, 0, r, 6], role, [side * 8, 6]);
        p.prop(side * 10, 2, Counter, [-side, 0]);
        if role == Kitchen {
            p.prop(side * 10, 4, Shelf, [-side, 0]);
            p.prop(side * 6, 3, Table, [-side, 0]);
        }
    }
    p.prop(kitchen * 4, 2, Counter, [-kitchen, 0]);
    p.prop(kitchen * 4, 3, Table, [-kitchen, 0]);
    p.prop(-kitchen * 4, 2, Chair, [0, 1]);
    p.enclosed([-2, 4, 2, 9], Staff, [2, 7]);
    p.cell(0, 0, Door);
    for center in [-6, 6] {
        p.fill([center - 5, 11, center + 5, 25], Room(Meeting));
        let aisle = if (roll >> 1) & 1 == 0 { 3 } else { -3 };
        p.cell(center + aisle, 10, Door);
        // Two clear rear strips, ten rows at one-tile pitch, three clear front
        // strips including the screen line. Each pair of aisles is two wide.
        for row in 13..=22 {
            for seat in BANK {
                p.prop(center + seat, row, Chair, [0, 1]);
            }
        }
        p.prop(center, 25, CinemaScreen, [0, -1]);
    }
    p.finish(0)
}

fn upper(site: Site, roll: u64) -> FloorPlan {
    use FloorCellKind::{Door, Opening, Room, Wall};
    use PropRole::*;
    use RoomKind::*;
    let mut p = Plate::new(site);
    p.fill([-12, 0, 12, 26], Wall);
    p.fill([-11, 1, 11, 6], Room(Circulation));
    p.enclosed([-12, 0, -4, 4], Storage, [-7, 4]);
    p.enclosed([4, 0, 12, 4], Staff, [7, 4]);
    p.prop(-10, 1, Shelf, [1, 0]);
    p.prop(10, 1, Table, [-1, 0]);
    for y in 5..=7 {
        p.cell(0, y, Opening);
    }
    for center in [-6, 6] {
        // The usable booth is 11 by 4 like the measured small pair. The
        // window partitions its leading edge from the auditorium air volume.
        p.fill([center - 5, 8, center + 5, 11], Room(Staff));
        p.cell(center + if roll & 4 == 0 { 2 } else { -2 }, 7, Door);
        p.fill([center - 5, 12, center + 5, 25], Opening);
        for x in center - 5..=center + 5 {
            let kind = if x == center {
                FloorEdgeKind::Window
            } else {
                FloorEdgeKind::Wall
            };
            p.edges
                .push(FloorEdge::new(site.at(x, 11), site.at(x, 12), kind));
        }
        p.prop(center, 11, FilmProjector, [0, 1]);
        p.prop(center - 4, 9, Shelf, [1, 0]);
        p.prop(center + 4, 9, Table, [-1, 0]);
    }
    p.finish(1)
}

pub(in crate::regional) fn build(seed: u64, entrance: Point, inward: [i32; 2]) -> BuildingPlan {
    debug_assert!(DIRS.contains(&inward));
    let site = Site { entrance, inward };
    let roll = sample(seed, PROGRAM, entrance.x, entrance.y);
    let grade = grade(site, roll);
    let upper = upper(site, roll);
    let flight = StairFlight {
        lower: site.pos(0, 8, 0),
        upper: site.pos(0, 4, 1),
        treads: [7, 6, 5].map(|y| site.at(0, y)),
    };
    BuildingPlan {
        id: entrance,
        door: entrance,
        kind: BuildingKind::Civic,
        storeys: 2,
        supply: site.at(1, 2),
        tiles: grade.cells.iter().map(|c| c.point).collect(),
        room_tiles: grade
            .cells
            .iter()
            .filter_map(|c| match c.kind {
                FloorCellKind::Room(role) => Some((c.point, role)),
                FloorCellKind::Door if c.point == entrance => {
                    Some((c.point, RoomKind::Circulation))
                }
                _ => None,
            })
            .collect(),
        props: grade.props.clone(),
        resolved_storeys: Some(Box::new(BuildingStoreys {
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
            id: entrance,
            floors: vec![grade, upper],
            stairs: vec![flight],
        })),
        dwellings: vec![],
        detached_family: None,
        storefront: None,
    }
}

/// This program has two grade screens and two upstairs projector machines.
pub fn is_twin(plan: &BuildingPlan) -> bool {
    plan.kind == BuildingKind::Civic
        && plan.storeys == 2
        && plan
            .props
            .iter()
            .filter(|p| p.role == PropRole::CinemaScreen)
            .count()
            == 2
        && plan
            .resolved_storeys
            .as_ref()
            .and_then(|s| s.floor(1))
            .is_some_and(|f| {
                f.props
                    .iter()
                    .filter(|p| p.role == PropRole::FilmProjector)
                    .count()
                    == 2
            })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Auditorium {
    pub number: u8,
    pub door: Point,
    pub screen: StoreyPosition,
    pub projector: StoreyPosition,
    pub projection_work: StoreyPosition,
    pub porthole: FloorEdge,
    /// World direction from the chairs and the booth toward the screen.
    pub facing: [i32; 2],
    pub seats: Vec<Point>,
}

impl Auditorium {
    /// The aisle square followed by one to three same-row seat squares. The
    /// caller applies reservations and occupancy before slipping into the row.
    /// Normal standing routes can stop on the first (clear) square.
    pub fn row_access(&self, seat: Point) -> Option<Vec<Point>> {
        if self.seats.binary_search(&seat).is_err() {
            return None;
        }
        let [dx, dy] = self.facing;
        let offset = (seat.x - self.screen.point.x) * dy - (seat.y - self.screen.point.y) * dx;
        let aisle = match offset {
            -5 => -4,
            -2..=0 => -3,
            1 | 2 => 3,
            5 => 4,
            _ => return None,
        };
        let delta = aisle - offset;
        Some(
            (0..=delta.abs())
                .rev()
                .map(|n| {
                    Point::new(
                        seat.x + dy * n * delta.signum(),
                        seat.y - dx * n * delta.signum(),
                    )
                })
                .collect(),
        )
    }
}

/// Resolve identities from the actual room component and the aligned physical
/// booth. Numbers increase left to right when a patron faces the screens.
pub fn screens(plan: &BuildingPlan) -> Option<[Auditorium; 2]> {
    if !is_twin(plan) {
        return None;
    }
    let storeys = plan.resolved_storeys.as_ref()?;
    let grade = storeys.floor(0)?;
    let upper = storeys.floor(1)?;
    let mut halls = Vec::new();
    for screen in grade
        .props
        .iter()
        .filter(|s| s.role == PropRole::CinemaScreen)
    {
        let [sx, sy] = *DIRS.get(usize::from(screen.facing))?;
        let [dx, dy] = [-sx, -sy];
        let room = grade.room_region(screen.point, |_| true);
        let door = grade
            .cells
            .iter()
            .find(|c| {
                c.kind == FloorCellKind::Door
                    && DIRS
                        .iter()
                        .any(|[a, b]| room.contains(&Point::new(c.point.x + a, c.point.y + b)))
            })?
            .point;
        let seats = grade
            .props
            .iter()
            .filter(|s| s.role == PropRole::Chair && room.contains(&s.point))
            .map(|s| s.point)
            .collect();
        let projector = upper
            .props
            .iter()
            .find(|p| {
                let (x, y) = (screen.point.x - p.point.x, screen.point.y - p.point.y);
                p.role == PropRole::FilmProjector
                    && DIRS.get(usize::from(p.facing)) == Some(&[dx, dy])
                    && x * dy == y * dx
                    && x * dx + y * dy > 0
            })?
            .point;
        let window =
            *upper.edge_between(projector, Point::new(projector.x + dx, projector.y + dy))?;
        if window.kind != FloorEdgeKind::Window {
            return None;
        }
        halls.push(Auditorium {
            number: 0,
            door,
            screen: StoreyPosition {
                point: screen.point,
                level: 0,
            },
            projector: StoreyPosition {
                point: projector,
                level: 1,
            },
            projection_work: StoreyPosition {
                point: Point::new(projector.x - dx, projector.y - dy),
                level: 1,
            },
            porthole: window,
            facing: [dx, dy],
            seats,
        });
    }
    halls.sort_by_key(|s| {
        (s.screen.point.x - plan.door.x) * s.facing[1]
            - (s.screen.point.y - plan.door.y) * s.facing[0]
    });
    let [mut first, mut second]: [_; 2] = halls.try_into().ok()?;
    first.number = 1;
    second.number = 2;
    Some([first, second])
}

#[cfg(test)]
mod tests;
