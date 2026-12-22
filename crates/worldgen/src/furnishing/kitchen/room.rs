use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::KitchenRunKind;
use crate::{
    BuildingPlan, Point, PropRole,
    storeys::{BuildingStoreys, FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
    windows::{compact_window_bay, upper_window_face},
};

const CARDINALS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn step(p: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

#[derive(Default)]
pub(in crate::furnishing) struct Reservations {
    pub(in crate::furnishing) occupied: BTreeSet<Point>,
    pub(in crate::furnishing) approaches: BTreeSet<Point>,
    doors: BTreeSet<Point>,
    stairs: BTreeSet<Point>,
    wall_fixtures: BTreeSet<Point>,
}

impl Reservations {
    pub(in crate::furnishing) fn new(
        building: &BuildingPlan,
        storeys: &BuildingStoreys,
        floor: &FloorPlan,
    ) -> Self {
        let mut reserved = Self::default();
        if floor.level == 0 {
            reserved.doors.extend([building.door, building.supply]);
        }
        for cell in &floor.cells {
            if cell.kind == Cell::Door {
                reserved.doors.insert(cell.point);
                reserved
                    .doors
                    .extend(CARDINALS.map(|d| step(cell.point, d)));
            }
        }
        for edge in &floor.edges {
            if let Edge::Door { anchor } = edge.kind {
                reserved.doors.extend([anchor, edge.a, edge.b]);
            }
        }
        for unit in &building.dwellings {
            if unit.entrance.level == floor.level {
                reserved.doors.insert(unit.entrance.point);
            }
        }
        for flight in &storeys.stairs {
            if [flight.lower.level, flight.upper.level].contains(&floor.level) {
                reserved
                    .stairs
                    .extend([flight.lower.point, flight.upper.point]);
                reserved.stairs.extend(flight.treads);
            }
        }
        for prop in &floor.props {
            reserved.occupied.insert(prop.point);
            reserved
                .approaches
                .insert(step(prop.point, CARDINALS[usize::from(prop.facing) % 4]));
        }
        for room in storeys.upper_home.get(&floor.level).into_iter().flatten() {
            for shelf in &room.shelves {
                reserved.wall_fixtures.insert(shelf.anchor);
                reserved.approaches.insert(shelf.approach);
            }
            if let Some(pantry) = room.pantry {
                reserved.wall_fixtures.insert(pantry.point);
                reserved.approaches.insert(pantry.approach);
            }
            for group in &room.activities {
                for fixture in &group.fixtures {
                    reserved.wall_fixtures.insert(fixture.point);
                    reserved.approaches.insert(fixture.approach);
                }
            }
        }
        reserved
    }

    pub(in crate::furnishing) fn protects_body(&self, point: Point) -> bool {
        self.doors.contains(&point)
            || self.stairs.contains(&point)
            || self.approaches.contains(&point)
            || self.wall_fixtures.contains(&point)
    }

    pub(in crate::furnishing) fn protects_opening(&self, point: Point) -> bool {
        self.doors.contains(&point) || self.stairs.contains(&point)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Seat {
    pub(super) point: Point,
    pub(super) approach: Point,
    pub(super) outward: u8,
    pub(super) role: Option<PropRole>,
}

pub(super) struct Proposal {
    pub(super) kind: KitchenRunKind,
    pub(super) seats: Vec<Seat>,
    pub(super) corner: Option<Point>,
}

pub(super) struct RoomFit<'a> {
    floor: &'a FloorPlan,
    kitchen: &'a BTreeSet<Point>,
    reserved: &'a Reservations,
    entrance: Point,
    baseline: BTreeSet<Point>,
}

impl<'a> RoomFit<'a> {
    pub(super) fn new(
        floor: &'a FloorPlan,
        building: &BuildingPlan,
        storeys: &BuildingStoreys,
        reserved: &'a Reservations,
        kitchen: &'a BTreeSet<Point>,
    ) -> Option<Self> {
        let starts = building
            .dwellings
            .iter()
            .filter(|unit| unit.entrance.level == floor.level)
            .map(|unit| unit.entrance.point)
            .chain((floor.level == 0).then_some(building.door))
            .chain(
                storeys
                    .stairs
                    .iter()
                    .filter(|flight| flight.upper.level == floor.level)
                    .map(|flight| flight.upper.point),
            );
        let (entrance, baseline) = starts
            .map(|p| (p, reachable(floor, p, &reserved.occupied)))
            .find(|(_, cells)| !cells.is_disjoint(kitchen))?;
        Some(Self {
            floor,
            kitchen,
            reserved,
            entrance,
            baseline,
        })
    }

    pub(super) fn wall_runs(&self, seed: u64, building: &BuildingPlan) -> Vec<Vec<Seat>> {
        let mut lines: BTreeMap<(u8, i32), Vec<Seat>> = BTreeMap::new();
        for &point in self.kitchen {
            let glazing =
                CARDINALS.map(|direction| aperture(self.floor, seed, building, point, direction));
            for (normal, direction) in CARDINALS.into_iter().enumerate() {
                if glazing[normal] || !backed_by_wall(self.floor, point, direction) {
                    continue;
                }
                let facing = (normal + 2) % 4;
                let approach = step(point, CARDINALS[facing]);
                if self.reserved.doors.contains(&point)
                    || self.reserved.stairs.contains(&point)
                    || self.reserved.stairs.contains(&approach)
                    || !self.kitchen.contains(&approach)
                    || !self.baseline.contains(&approach)
                    || self.floor.edge_between(point, approach).is_some()
                {
                    continue;
                }
                let role = self
                    .floor
                    .props
                    .iter()
                    .find(|slot| {
                        slot.point == point
                            && matches!(slot.role, PropRole::Counter | PropRole::Shelf)
                            && usize::from(slot.facing) == facing
                    })
                    .map(|slot| slot.role);
                if role.is_none()
                    && (glazing.into_iter().any(|window| window)
                        || !self.baseline.contains(&point)
                        || self.reserved.approaches.contains(&point)
                        || self.reserved.wall_fixtures.contains(&point))
                {
                    continue;
                }
                let line = if normal % 2 == 0 { point.y } else { point.x };
                lines.entry((normal as u8, line)).or_default().push(Seat {
                    point,
                    approach,
                    outward: normal as u8,
                    role,
                });
            }
        }
        let mut runs = Vec::new();
        for ((normal, _), mut line) in lines {
            let along = |seat: &Seat| {
                if normal % 2 == 0 {
                    seat.point.x
                } else {
                    seat.point.y
                }
            };
            line.sort_unstable_by_key(along);
            let mut from = 0;
            for (index, pair) in line.windows(2).enumerate() {
                if along(&pair[1]) - along(&pair[0]) != 1 {
                    runs.push(line[from..=index].to_vec());
                    from = index + 1;
                }
            }
            runs.push(line[from..].to_vec());
        }
        runs.sort_unstable_by_key(|run| {
            (std::cmp::Reverse(run.len()), run[0].point, run[0].outward)
        });
        runs
    }

    pub(super) fn straight(&self, walls: &[Vec<Seat>]) -> Option<Proposal> {
        let longest = walls.first()?.len();
        for length in (2..=longest).rev() {
            for wall in walls.iter().take_while(|wall| wall.len() >= length) {
                if let Some(seats) = wall.windows(length).find(|seats| self.can_place(seats)) {
                    return Some(Proposal {
                        kind: KitchenRunKind::Straight,
                        seats: seats.to_vec(),
                        corner: None,
                    });
                }
            }
        }
        None
    }

    pub(super) fn single(&self, walls: &[Vec<Seat>]) -> Option<Proposal> {
        walls.iter().flatten().copied().find_map(|seat| {
            self.can_place(&[seat]).then(|| Proposal {
                kind: KitchenRunKind::Single,
                seats: vec![seat],
                corner: None,
            })
        })
    }

    pub(super) fn return_run(&self, walls: &[Vec<Seat>]) -> Option<Proposal> {
        let mut best: Option<(usize, Proposal)> = None;
        for (i, a) in walls.iter().enumerate() {
            for b in walls
                .iter()
                .skip(i + 1)
                .filter(|b| a[0].outward % 2 != b[0].outward % 2)
            {
                let a_side = CARDINALS[usize::from(a[0].outward)];
                let b_side = CARDINALS[usize::from(b[0].outward)];
                let corner = if a[0].outward % 2 == 0 {
                    Point::new(b[0].point.x, a[0].point.y)
                } else {
                    Point::new(a[0].point.x, b[0].point.y)
                };
                if !self.kitchen.contains(&corner)
                    || !backed_by_wall(self.floor, corner, a_side)
                    || !backed_by_wall(self.floor, corner, b_side)
                {
                    continue;
                }
                let (a_leg, a_gap) = leg(a, corner, (-b_side.0, -b_side.1));
                let (b_leg, b_gap) = leg(b, corner, (-a_side.0, -a_side.1));
                let gap = a_gap + b_gap;
                for (a_len, b_len) in (1..=a_leg.len())
                    .rev()
                    .flat_map(|a_len| (1..=b_leg.len()).rev().map(move |b_len| (a_len, b_len)))
                {
                    let length = a_len + b_len;
                    if best.as_ref().is_some_and(|(old_gap, previous)| {
                        length < previous.seats.len()
                            || length == previous.seats.len() && gap >= *old_gap
                    }) {
                        continue;
                    }
                    let seats = a_leg[..a_len]
                        .iter()
                        .chain(&b_leg[..b_len])
                        .copied()
                        .collect::<Vec<_>>();
                    if self.can_place(&seats) {
                        best = Some((
                            gap,
                            Proposal {
                                kind: KitchenRunKind::Return,
                                seats,
                                corner: Some(corner),
                            },
                        ));
                    }
                }
            }
        }
        best.map(|(_, candidate)| candidate)
    }

    fn can_place(&self, seats: &[Seat]) -> bool {
        let new: BTreeSet<_> = seats
            .iter()
            .filter(|seat| seat.role.is_none())
            .map(|seat| seat.point)
            .collect();
        if new.is_empty() || seats.iter().any(|seat| new.contains(&seat.approach)) {
            return false;
        }
        let occupied = self.reserved.occupied.union(&new).copied().collect();
        let after = reachable(self.floor, self.entrance, &occupied);
        after.len() + new.len() == self.baseline.len()
            && seats.iter().all(|seat| after.contains(&seat.approach))
            && self
                .baseline
                .iter()
                .all(|p| new.contains(p) || after.contains(p))
    }
}

// A return can miss the first seat next to its fixed junction, allowing an
// existing counter's working side or a window buffer to stay in use.
fn leg(wall: &[Seat], corner: Point, inward: (i32, i32)) -> (Vec<Seat>, usize) {
    let first = step(corner, inward);
    let second = step(first, inward);
    let Some(index) = wall
        .iter()
        .position(|seat| seat.point == first)
        .or_else(|| wall.iter().position(|seat| seat.point == second))
    else {
        return (Vec::new(), 0);
    };
    let gap = usize::from(wall[index].point != first);
    let direction = inward.0 + inward.1;
    let points = if direction > 0 {
        wall[index..].to_vec()
    } else {
        wall[..=index].iter().rev().copied().collect()
    };
    (points, gap)
}

pub(in crate::furnishing) fn backed_by_wall(
    floor: &FloorPlan,
    point: Point,
    direction: (i32, i32),
) -> bool {
    let wall = step(point, direction);
    match floor.edge_between(point, wall).map(|edge| edge.kind) {
        Some(Edge::Wall) => true,
        Some(_) => false,
        None => floor.cell(wall) == Some(Cell::Wall),
    }
}

pub(in crate::furnishing) fn aperture(
    floor: &FloorPlan,
    seed: u64,
    building: &BuildingPlan,
    point: Point,
    outward: (i32, i32),
) -> bool {
    let wall = step(point, outward);
    if floor
        .edge_between(point, wall)
        .is_some_and(|edge| edge.kind == Edge::Window)
    {
        return true;
    }
    if let Some(window) = upper_window_face(building, floor.level, point, outward) {
        return window.is_some();
    }
    floor.cell(wall) == Some(Cell::Wall)
        && floor.cell(step(wall, outward)).is_none()
        && (building.domestic_window_side(seed, floor, wall) == Some(outward)
            || CARDINALS
                .iter()
                .position(|&side| side == outward)
                .and_then(|dir| compact_window_bay(floor, wall, dir))
                .is_some())
}

pub(in crate::furnishing) fn reachable(
    floor: &FloorPlan,
    entrance: Point,
    occupied: &BTreeSet<Point>,
) -> BTreeSet<Point> {
    let open = |p| floor.cell(p).is_some_and(Cell::walkable) && !occupied.contains(&p);
    if !open(entrance) {
        return BTreeSet::new();
    }
    let mut found = BTreeSet::from([entrance]);
    let mut pending = VecDeque::from([entrance]);
    while let Some(point) = pending.pop_front() {
        for next in CARDINALS.map(|side| step(point, side)) {
            if open(next)
                && !matches!(
                    floor.edge_between(point, next).map(|edge| edge.kind),
                    Some(Edge::Wall | Edge::Window)
                )
                && found.insert(next)
            {
                pending.push_back(next);
            }
        }
    }
    found
}
