//! Fit a setback reading floor and stair to the finished public library.

use std::collections::{BTreeSet, VecDeque};

use crate::{
    Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{FloorCell, FloorCellKind as Cell, FloorPlan, StairFlight, StoreyPosition},
};

use super::CivicSite;

const DIRECTIONS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const STAIR_RANK: u64 = 0xb819_bf0f_b56e_368e;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct Plate {
    left: i32,
    right: i32,
    front: i32,
    back: i32,
    wide: bool,
}

impl Plate {
    fn interior(self, x: i32, y: i32) -> bool {
        (self.left + 1..self.right).contains(&x) && (self.front + 1..self.back).contains(&y)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct UpperReading {
    plate: Plate,
    pub(super) flight: StairFlight,
}

pub(super) fn fit(site: CivicSite, seed: u64) -> Option<UpperReading> {
    let building = site.plan();
    let structure = building.resolved_storeys.as_deref()?;
    let grade = structure.floor(0)?;
    let public = structure.reachable_cells(at(site.id, 0), |door| door.point == site.id);
    // Keep every old fixture's cardinal working sides as well as the clear door landings.
    let protected: BTreeSet<_> = grade
        .props
        .iter()
        .map(|slot| slot.point)
        .chain(
            grade
                .cells
                .iter()
                .filter(|cell| cell.kind == Cell::Door)
                .map(|cell| cell.point),
        )
        .flat_map(neighbors)
        .collect();

    let mut candidates = Vec::new();
    for wide in [true, false] {
        if wide && site.half_width < 9 {
            continue;
        }
        let plate = Plate {
            // The existing side wall bears one full edge. The opposite wall and
            // street facade both step in from the completed grade shell.
            left: -site.half_width,
            right: if wide { 4 } else { 2 },
            front: site.front + 2,
            back: site.divided_at - i32::from(!wide),
            wide,
        };
        if plate.back - plate.front < 7 {
            continue;
        }
        for x in plate.left + 1..plate.right {
            for y in plate.front + 1..plate.back {
                for (turn, [dx, dy]) in DIRECTIONS.into_iter().enumerate() {
                    let line = |length: i32, side: i32| {
                        (x + length * dx + side * dy, y + length * dy - side * dx)
                    };
                    let valid = (-1..=1).all(|side| {
                        (0..5).all(|length| {
                            let (cx, cy) = line(length, side);
                            let point = site.world(cx, cy);
                            plate.interior(cx, cy)
                                && matches!(
                                    grade.cell(point),
                                    Some(Cell::Room(RoomKind::Reading | RoomKind::Circulation))
                                )
                                && public.contains(&at(point, 0))
                                && (side != 0
                                    || !(1..=3).contains(&length)
                                    || !protected.contains(&point))
                        })
                    });
                    if !valid {
                        continue;
                    }
                    let point = |length| {
                        let (cx, cy) = line(length, 0);
                        site.world(cx, cy)
                    };
                    let flight = StairFlight {
                        lower: at(point(0), 0),
                        upper: at(point(4), 1),
                        treads: [point(1), point(2), point(3)],
                    };
                    candidates.push((
                        (
                            !wide,
                            y - site.front + x.abs(),
                            sample(
                                seed,
                                STAIR_RANK ^ turn as u64,
                                flight.lower.point.x,
                                flight.lower.point.y,
                            ),
                        ),
                        UpperReading { plate, flight },
                    ));
                }
            }
        }
    }
    candidates.sort_unstable_by_key(|(priority, _)| *priority);
    candidates
        .into_iter()
        .map(|(_, fit)| fit)
        .find(|fit| fit.floor(site).is_some())
}

impl UpperReading {
    pub(super) fn floor(self, site: CivicSite) -> Option<FloorPlan> {
        let Plate {
            left,
            right,
            front,
            back,
            wide,
        } = self.plate;
        let flight = self.flight;
        let start = flight.lower.point;
        let step = flight.treads[0];
        let (dx, dy) = (step.x - start.x, step.y - start.y);
        let aisle: BTreeSet<_> = (0..5)
            .flat_map(|i| {
                (-1..=1)
                    .map(move |j| Point::new(start.x + i * dx + j * dy, start.y + i * dy - j * dx))
            })
            .collect();
        let mut cells = Vec::new();
        for x in left..=right {
            for y in front..=back {
                let point = site.world(x, y);
                let kind = if !self.plate.interior(x, y) {
                    Cell::Wall
                } else if flight.treads.contains(&point) {
                    Cell::Opening
                } else if aisle.contains(&point) {
                    Cell::Room(RoomKind::Circulation)
                } else {
                    Cell::Room(RoomKind::Reading)
                };
                cells.push(FloorCell { point, kind });
            }
        }
        cells.sort_unstable_by_key(|cell| cell.point);
        let mut floor = FloorPlan {
            level: 1,
            cells,
            props: Vec::new(),
            edges: Vec::new(),
        };
        let mut reserved = aisle;
        let mut stances = BTreeSet::new();
        for row in [back - 2, front + 2, back - 3, front + 3] {
            if floor.props.len() == if wide { 4 } else { 2 } {
                break;
            }
            for x in [left + 3, right - 3, left + 4] {
                if fit_fixtures(
                    site,
                    &mut floor,
                    &mut reserved,
                    &mut stances,
                    [
                        (x, row, PropRole::Table, [0, -1]),
                        (x + 1, row, PropRole::Chair, [0, -1]),
                    ],
                ) {
                    break;
                }
            }
        }
        if floor.props.is_empty() {
            return None;
        }
        let mut shelves = 0;
        for (column, facing) in [(left + 1, [1, 0]), (right - 1, [-1, 0])] {
            for row in front + 2..=back - 2 {
                shelves += usize::from(fit_fixtures(
                    site,
                    &mut floor,
                    &mut reserved,
                    &mut stances,
                    [(column, row, PropRole::Shelf, facing)],
                ));
            }
        }
        if shelves < 3 {
            return None;
        }
        floor.props.sort_unstable_by_key(|prop| prop.point);
        let free: BTreeSet<_> = floor
            .cells
            .iter()
            .filter(|cell| {
                cell.kind.walkable()
                    && floor
                        .props
                        .binary_search_by_key(&cell.point, |p| p.point)
                        .is_err()
            })
            .map(|cell| cell.point)
            .collect();
        let mut reached = BTreeSet::from([flight.upper.point]);
        let mut pending = VecDeque::from([flight.upper.point]);
        while let Some(point) = pending.pop_front() {
            for next in neighbors(point) {
                if free.contains(&next) && reached.insert(next) {
                    pending.push_back(next);
                }
            }
        }
        (reached == free && stances.is_subset(&reached)).then_some(floor)
    }
}

fn fit_fixtures<const N: usize>(
    site: CivicSite,
    floor: &mut FloorPlan,
    reserved: &mut BTreeSet<Point>,
    stances: &mut BTreeSet<Point>,
    fixtures: [(i32, i32, PropRole, [i32; 2]); N],
) -> bool {
    let fixtures = fixtures.map(|(x, y, role, facing @ [dx, dy])| {
        (
            PropSlot {
                point: site.world(x, y),
                role,
                facing: site.facing(facing),
            },
            site.world(x + dx, y + dy),
        )
    });
    let clear = |point| {
        floor.cell(point) == Some(Cell::Room(RoomKind::Reading)) && !reserved.contains(&point)
    };
    if !fixtures
        .iter()
        .all(|(slot, stand)| clear(slot.point) && clear(*stand))
    {
        return false;
    }
    for (slot, stand) in fixtures {
        reserved.extend([slot.point, stand]);
        stances.insert(stand);
        floor.props.push(slot);
    }
    true
}

fn at(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}

fn neighbors(point: Point) -> [Point; 4] {
    DIRECTIONS.map(|[dx, dy]| Point::new(point.x + dx, point.y + dy))
}
