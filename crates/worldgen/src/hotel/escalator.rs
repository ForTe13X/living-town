//! Fit a grade-to-concourse moving stair beside the existing fixed flights.

use std::collections::{BTreeSet, VecDeque};

use crate::{
    BuildingPlan, Point, PropRole,
    furnishing::lodging::public_waiting,
    storeys::{BuildingStoreys, FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

use super::{HotelSite, HotelSpace};

const DIRECTIONS: [Point; 4] = [
    Point::new(0, -1),
    Point::new(1, 0),
    Point::new(0, 1),
    Point::new(-1, 0),
];
const UPPER_INDEX: i32 = 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HotelEscalator {
    pub hotel: Point,
    pub lower: StoreyPosition,
    pub upper: StoreyPosition,
    /// Cardinal vector from the lower landing through the rising stair.
    pub inward: Point,
    /// Cardinal offset from the signed primary lane to the second lane.
    pub other_lane: Point,
}

impl HotelEscalator {
    pub fn contains(self, point: Point) -> bool {
        self.coordinates(point).is_some()
    }

    /// The grade slab remains supported beneath the machine. These are its
    /// occupied squares, excluding both landings.
    pub fn run_at(self, point: Point) -> Option<(u8, u8)> {
        self.coordinates(point)
            .filter(|&(index, _)| (1..UPPER_INDEX as u8).contains(&index))
    }

    /// The same run is the opening cut into the upper concourse slab.
    pub fn opening_at(self, point: Point) -> bool {
        self.run_at(point).is_some()
    }

    /// Longitudinal index and lane for any point on either landing or the run.
    pub fn coordinates(self, point: Point) -> Option<(u8, u8)> {
        let dx = point.x - self.lower.point.x;
        let dy = point.y - self.lower.point.y;
        let index = dx * self.inward.x + dy * self.inward.y;
        let lane = dx * self.other_lane.x + dy * self.other_lane.y;
        ((0..=UPPER_INDEX).contains(&index) && (0..=1).contains(&lane))
            .then_some((index as u8, lane as u8))
    }

    fn at(self, index: i32, lane: i32) -> Point {
        offset(
            offset(self.lower.point, self.inward, index),
            self.other_lane,
            lane,
        )
    }
}

pub(super) fn fit(site: HotelSite, seed: u64, plan: &mut BuildingPlan) -> Option<HotelEscalator> {
    let storeys = plan.resolved_storeys.as_ref()?;
    let grade = storeys.floor(0)?;
    let upper = storeys.floor(1)?;
    let upper_start = storeys.stairs.iter().find_map(|flight| {
        let at = flight.upper;
        (at.level == 1 && site.space_at(seed, at.point, 1) == Some(HotelSpace::Transfer))
            .then_some(at.point)
    })?;
    let mut ground = GuestWalk::new(storeys, grade, plan.door);
    if let Some(waiting) = public_waiting(plan)
        && let Some(rug) = &waiting.rug
    {
        ground.reserved.extend(rug.cells.iter().copied());
    }
    let concourse = GuestWalk::new(storeys, upper, upper_start);
    let lane = Point::new(site.inward.y.abs(), site.inward.x.abs());

    // The normal positions flank the two fixed stairs in the lobby. There
    // must be a full metre of public floor between the fixed and moving runs.
    let machine = [40, 29, 41, 28, 42, 27, 43, 26].into_iter().find_map(|x| {
        (3..=5).find_map(|depth| {
            let lower = site.world(Point::new(x, depth));
            let upper = offset(lower, site.inward, UPPER_INDEX);
            let link = HotelEscalator {
                hotel: site.entrance,
                lower: StoreyPosition {
                    point: lower,
                    level: 0,
                },
                upper: StoreyPosition {
                    point: upper,
                    level: 1,
                },
                inward: site.inward,
                other_lane: lane,
            };
            let public = (0..=UPPER_INDEX).all(|index| {
                (0..=1).all(|lane| {
                    let at = link.at(index, lane);
                    site.space_at(seed, at, 0) == Some(HotelSpace::Lobby)
                        && site.space_at(seed, at, 1) == Some(HotelSpace::Transfer)
                })
            });
            let fixed_side = if x >= 40 { -1 } else { 2 };
            (public
                && ground.strip(link, -2..=UPPER_INDEX)
                && ground.bridge(link, fixed_side)
                && concourse.strip(link, 0..=UPPER_INDEX + 2)
                && concourse.bridge(link, -1)
                && concourse.bridge(link, 2)
                && ground.retains_access(link, -2..=0)
                && concourse.retains_access(link, UPPER_INDEX..=UPPER_INDEX + 2))
            .then_some(link)
        })
    })?;
    let floor = plan
        .resolved_storeys
        .as_mut()?
        .floors
        .iter_mut()
        .find(|floor| floor.level == 1)?;
    for cell in &mut floor.cells {
        if machine.opening_at(cell.point) {
            cell.kind = FloorCellKind::Opening;
        }
    }
    Some(machine)
}

struct GuestWalk<'a> {
    floor: &'a FloorPlan,
    start: Point,
    clear: BTreeSet<Point>,
    reserved: BTreeSet<Point>,
}

impl<'a> GuestWalk<'a> {
    fn new(storeys: &BuildingStoreys, floor: &'a FloorPlan, start: Point) -> Self {
        let occupied: BTreeSet<_> = floor.props.iter().map(|prop| prop.point).collect();
        let clear = floor
            .cells
            .iter()
            .filter(|cell| cell.kind.walkable() && !occupied.contains(&cell.point))
            .map(|cell| cell.point)
            .collect();
        let mut reserved = BTreeSet::from([start]);
        for flight in &storeys.stairs {
            if [flight.lower.level, flight.upper.level].contains(&floor.level) {
                reserved.extend([flight.lower.point, flight.upper.point]);
                reserved.extend(flight.treads);
            }
        }
        for edge in &floor.edges {
            if let FloorEdgeKind::Door { anchor } = edge.kind {
                reserved.extend([edge.a, edge.b, anchor]);
            }
        }
        for prop in &floor.props {
            let direction = DIRECTIONS[usize::from(prop.facing % 4)];
            reserved.insert(offset(prop.point, direction, 1));
            if prop.role == PropRole::Counter {
                reserved.insert(offset(prop.point, direction, -1));
            }
        }
        Self {
            floor,
            start,
            clear,
            reserved,
        }
    }

    fn strip(&self, link: HotelEscalator, indices: std::ops::RangeInclusive<i32>) -> bool {
        let last = *indices.end();
        indices.into_iter().all(|index| {
            let a = link.at(index, 0);
            let b = link.at(index, 1);
            [a, b]
                .iter()
                .all(|p| self.clear.contains(p) && !self.reserved.contains(p))
                && self.floor.edge_between(a, b).is_none()
                && (index == last
                    || (0..=1).all(|lane| {
                        self.floor
                            .edge_between(link.at(index, lane), link.at(index + 1, lane))
                            .is_none()
                    }))
        })
    }

    fn bridge(&self, link: HotelEscalator, beside: i32) -> bool {
        (0..=UPPER_INDEX).all(|index| {
            let point = link.at(index, beside);
            self.clear.contains(&point)
                && (index == UPPER_INDEX
                    || self
                        .floor
                        .edge_between(point, link.at(index + 1, beside))
                        .is_none())
                && (![0, UPPER_INDEX].contains(&index)
                    || self
                        .floor
                        .edge_between(point, link.at(index, beside.clamp(0, 1)))
                        .is_none())
        })
    }

    fn retains_access(&self, link: HotelEscalator, landing: std::ops::RangeInclusive<i32>) -> bool {
        let clear = |p| self.clear.contains(&p) && !link.opening_at(p);
        let reachable = self.reach(clear, false);
        if !self
            .reach(|p| self.clear.contains(&p), false)
            .into_iter()
            .all(|p| link.opening_at(p) || reachable.contains(&p))
            || !landing
                .into_iter()
                .all(|index| (0..=1).all(|lane| reachable.contains(&link.at(index, lane))))
        {
            return false;
        }
        let wide = self.reach(clear, true);
        self.reach(|p| self.clear.contains(&p), true)
            .intersection(&self.reserved)
            .all(|p| wide.contains(p))
    }

    fn reach(&self, clear: impl Fn(Point) -> bool, wide: bool) -> BTreeSet<Point> {
        if !clear(self.start) {
            return BTreeSet::new();
        }
        let pass = |a, b| {
            self.floor
                .edge_between(a, b)
                .is_none_or(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
        };
        let mut reached = BTreeSet::from([self.start]);
        let mut queue = VecDeque::from([self.start]);
        while let Some(a) = queue.pop_front() {
            for (i, direction) in DIRECTIONS.into_iter().enumerate() {
                let b = offset(a, direction, 1);
                if reached.contains(&b) || !clear(b) || !pass(a, b) {
                    continue;
                }
                if wide
                    && [DIRECTIONS[(i + 1) % 4], DIRECTIONS[(i + 3) % 4]]
                        .into_iter()
                        .all(|side| {
                            let c = offset(a, side, 1);
                            let d = offset(b, side, 1);
                            !clear(c) || !clear(d) || !pass(a, c) || !pass(b, d) || !pass(c, d)
                        })
                {
                    continue;
                }
                reached.insert(b);
                queue.push_back(b);
            }
        }
        reached
    }
}

fn offset(p: Point, direction: Point, distance: i32) -> Point {
    Point::new(p.x + direction.x * distance, p.y + direction.y * distance)
}
