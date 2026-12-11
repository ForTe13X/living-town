//! Standing circulation ends at a real aisle. A ticketed patron can then
//! advance laterally past chair backs in the assigned row, a seat at a time.
use super::{
    Activity, Person,
    paths::Paths,
    plan::{DIRECTIONS, Duties, Plan, offset},
};
use crate::{
    Sandbox,
    cinema::{FEATURE_TICKS, phase},
};
use std::collections::BTreeSet;
use worldgen::{Point, regional::venue::twin::Auditorium};

#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    pub seat: Point,
    aisle: Point,
    facing: u8,
    program: u8,
}

impl Row {
    pub fn contains(self, p: Point) -> bool {
        p.x >= self.seat.x.min(self.aisle.x)
            && p.x <= self.seat.x.max(self.aisle.x)
            && p.y >= self.seat.y.min(self.aisle.y)
            && p.y <= self.seat.y.max(self.aisle.y)
    }
}

pub(super) fn audience(
    hall: &Auditorium,
    duty: Duties,
    cells: &BTreeSet<Point>,
    starts: &mut Vec<Point>,
    posts: &mut Vec<Duties>,
) {
    let [dx, dy] = hall.facing;
    let facing = DIRECTIONS.iter().position(|&d| d == (dx, dy)).unwrap() as u8;
    let seed = super::plan::mix(
        (u64::from(hall.screen.point.x as u32) << 32) | u64::from(hall.screen.point.y as u32),
    );
    let screen = hall.screen.point;
    let mut depths: Vec<_> = hall
        .seats
        .iter()
        .map(|p| (screen.x - p.x) * dx + (screen.y - p.y) * dy)
        .collect();
    depths.sort_unstable();
    depths.dedup();
    if depths.is_empty() {
        return;
    }
    let first_row = (seed % depths.len() as u64) as usize;
    let mut reserved = BTreeSet::new();
    // Fill both wall banks and the center. Short halls can share a row once
    // the two tickets have separate movement from their respective aisles.
    for (slot, lateral) in [-5, 0, 5, -1, 1, 2].into_iter().enumerate() {
        let assignment = (0..depths.len()).find_map(|alternate| {
            let depth = depths[(first_row + slot * 3 + alternate) % depths.len()];
            let seat = Point::new(
                screen.x + lateral * dy - depth * dx,
                screen.y - lateral * dx - depth * dy,
            );
            let route = hall.row_access(seat)?;
            let aisle = *route.first()?;
            if route.iter().any(|p| reserved.contains(p)) {
                return None;
            }
            let start = (1..=10)
                .map(|n| Point::new(aisle.x - dx * n, aisle.y - dy * n))
                .take_while(|p| cells.contains(p))
                .filter(|p| {
                    !starts.contains(p) && (p.x - hall.door.x) * dx + (p.y - hall.door.y) * dy > 0
                })
                .min_by_key(|p| p.x.abs_diff(hall.door.x) + p.y.abs_diff(hall.door.y))
                .or_else(|| (!starts.contains(&aisle)).then_some(aisle))?;
            Some((seat, route, aisle, start))
        });
        let Some((seat, route, aisle, start)) = assignment else {
            continue;
        };
        reserved.extend(route);
        starts.push(start);
        posts.push(Duties {
            row: Some(Row {
                seat,
                aisle,
                facing,
                program: hall.number - 1,
            }),
            patron_seat: Some((seat, facing)),
            support: false,
            ..duty
        });
    }
}

// True when this tick has been handled. During the break, patrons outside
// their row rejoin ordinary navigation to eat from reachable physical stock.
pub(super) fn advance(
    world: &Sandbox,
    plan: &Plan,
    row: Row,
    tick: u64,
    person: &mut Person,
    occupied: &super::OccupiedGrid,
) -> bool {
    let showing = phase(tick, row.program) < FEATURE_TICKS;
    if !showing && (!row.contains(person.point) || person.point == row.aisle) {
        return false;
    }
    if showing && person.point == row.seat {
        if person.activity != Activity::Resting {
            person.jobs = person.jobs.saturating_add(1);
        }
        person.activity = Activity::Resting;
        person.facing = row.facing;
        return true;
    }
    let next = if row.contains(person.point) {
        let target = if showing { row.seat } else { row.aisle };
        let dx = (target.x - person.point.x).signum();
        let dy = (target.y - person.point.y).signum();
        DIRECTIONS
            .iter()
            .position(|&v| v == (dx, dy))
            .map(|i| i as u8)
    } else {
        Paths::from(world, plan, person.point, occupied)
            .get(row.aisle)
            .map(|(_, side)| side)
    };
    if let Some(side) = next {
        let to = offset(person.point, side);
        if to != world.player()
            && !occupied.contains(&plan.key.at(to))
            && plan.can_cross(world, person.point, to)
        {
            person.point = to;
            person.facing = side;
            person.activity = Activity::Walking;
            return true;
        }
    }
    person.activity = Activity::Waiting;
    true
}
