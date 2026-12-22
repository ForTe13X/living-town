use super::{
    ActivityGroup, ActivityKind, ActivityRole, KitchenCupboard,
    template::{DiningSeats, SIDES, Template, step},
};
use crate::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    furnishing::{
        dressing::{RoomDressing, room_dressings},
        houseplants::{Houseplant, PlantMount, houseplants},
        seating::{SeatingGroup, SeatingRug},
        upper_home::{UpperProgram, UpperRoom},
    },
    sample,
    storeys::{BuildingStoreys, FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// An adjacency list of the private unit, with structural walls, solids and floor
/// plants removed. New masks must preserve every formerly accessible square.
struct RoomFit<'a> {
    floor: &'a FloorPlan,
    room: &'a UpperRoom,
    seats: Vec<Point>,
    baseline: BTreeSet<Point>,
    links: BTreeMap<Point, Vec<Point>>,
    reserved: BTreeSet<Point>,
    rug_clearance: BTreeSet<Point>,
    rugs: BTreeSet<Point>,
    bays: BTreeSet<Point>,
    seed: u64,
}

fn reachable(
    start: Point,
    links: &BTreeMap<Point, Vec<Point>>,
    blocked: &BTreeSet<Point>,
) -> BTreeSet<Point> {
    let mut seen = BTreeSet::new();
    if !links.contains_key(&start) || blocked.contains(&start) {
        return seen;
    }
    seen.insert(start);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        for &q in &links[&p] {
            if !blocked.contains(&q) && seen.insert(q) {
                queue.push_back(q);
            }
        }
    }
    seen
}

impl<'a> RoomFit<'a> {
    fn new(
        seed: u64,
        building: &BuildingPlan,
        levels: &BuildingStoreys,
        floor: &'a FloorPlan,
        room: &'a UpperRoom,
        decor: &[RoomDressing],
        plants: &[Houseplant],
    ) -> Option<Self> {
        let unit = building
            .dwellings
            .iter()
            .find(|u| u.entrance == room.entrance)?;
        let mut unavailable: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
        unavailable.extend(
            plants
                .iter()
                .filter(|p| p.mount == PlantMount::Floor)
                .map(|p| p.anchor),
        );
        let walk: BTreeSet<_> = unit
            .cells
            .iter()
            .copied()
            .chain([unit.entrance.point])
            .filter(|&p| !unavailable.contains(&p) && floor.cell(p).is_some_and(Cell::walkable))
            .collect();
        let links = walk
            .iter()
            .map(|&p| {
                let next = (0..4)
                    .map(|s| step(p, s))
                    .filter(|&q| {
                        walk.contains(&q)
                            && floor
                                .edge_between(p, q)
                                .is_none_or(|e| matches!(e.kind, Edge::Door { .. }))
                    })
                    .collect();
                (p, next)
            })
            .collect();
        let baseline = reachable(room.entrance.point, &links, &BTreeSet::new());
        let bays: BTreeSet<_> = room
            .frontage
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|b| b.inside)
            .collect();
        let mut reserved = bays.clone();
        reserved.extend([room.entrance.point, room.landing.point]);
        reserved.extend(plants.iter().flat_map(|p| [p.anchor, p.approach]));
        reserved.extend(decor.iter().map(|d| d.anchor));
        reserved.extend(room.shelves.iter().flat_map(|s| [s.anchor, s.approach]));
        for s in &levels.stairs {
            if [s.lower.level, s.upper.level].contains(&floor.level) {
                reserved.extend(s.treads);
            }
        }
        for cell in &floor.cells {
            if cell.kind == Cell::Door {
                reserved.extend((0..4).map(|s| step(cell.point, s)));
            }
        }
        for edge in &floor.edges {
            if matches!(edge.kind, Edge::Door { .. }) {
                reserved.extend([edge.a, edge.b]);
            }
        }
        let rug_clearance = reserved.clone();
        for s in &floor.props {
            let preferred = step(s.point, s.facing);
            let accessible =
                |q: &Point| baseline.contains(q) && floor.edge_between(s.point, *q).is_none();
            if accessible(&preferred) {
                reserved.insert(preferred);
            } else if let Some(q) = (0..4).map(|d| step(s.point, d)).filter(accessible).min() {
                reserved.insert(q);
            }
        }
        let mut seats = Vec::new();
        let mut rugs = BTreeSet::new();
        for g in levels.seating.get(&floor.level).into_iter().flatten() {
            if g.seats
                .first()
                .is_some_and(|p| room.cells.binary_search(p).is_ok())
            {
                seats.extend(g.seats.iter().copied());
                reserved.extend(g.viewing_lane());
                if let Some(r) = &g.rug {
                    rugs.extend(&r.cells);
                }
            }
        }
        if seats.is_empty() {
            return None;
        }
        reserved.extend(&rugs);
        Some(Self {
            floor,
            room,
            seats,
            baseline,
            links,
            reserved,
            rug_clearance,
            rugs,
            bays,
            seed,
        })
    }
    fn wall(&self, p: Point, facing: u8) -> bool {
        let outward = (facing + 2) % 4;
        let wall = step(p, outward);
        if self
            .room
            .frontage
            .iter()
            .flatten()
            .any(|b| b.inside == p && b.outward == SIDES[usize::from(outward)])
        {
            return false;
        }
        match self.floor.edge_between(p, wall) {
            Some(edge) => edge.kind == Edge::Wall,
            None => self.floor.cell(wall) == Some(Cell::Wall),
        }
    }

    fn place(&self, group: &mut ActivityGroup, previous: &[ActivityGroup]) -> bool {
        let inside = |p: &Point| self.room.cells.binary_search(p).is_ok();
        let mut blocked = BTreeSet::new();
        let mut previous_rug = BTreeSet::new();
        let mut operating = BTreeSet::new();
        for g in previous {
            blocked.extend(g.fixtures.iter().map(|s| s.point));
            previous_rug.extend(g.rug.iter().copied());
            operating.extend(g.fixtures.iter().map(|s| s.approach));
        }
        if group.rug.iter().any(|p| {
            !inside(p)
                || !self.baseline.contains(p)
                || self.rugs.contains(p)
                || self.bays.contains(p)
                || blocked.contains(p)
                || previous_rug.contains(p)
        }) {
            return false;
        }
        for s in &group.fixtures {
            if !inside(&s.point)
                || !self.baseline.contains(&s.point)
                || self.reserved.contains(&s.point)
                || previous_rug.contains(&s.point)
                || operating.contains(&s.point)
                || !blocked.insert(s.point)
            {
                return false;
            }
            use ActivityRole::*;
            if matches!(
                s.role,
                PianoLeft | PianoRight | Bookcase | ComputerDesk | LampDesk
            ) && !self.wall(s.point, s.facing)
            {
                return false;
            }
        }
        // A rug and a row of adjoining units must never span an interior partition.
        for (i, s) in group.fixtures.iter().enumerate() {
            if group.fixtures[i + 1..]
                .iter()
                .any(|t| self.floor.edge_between(s.point, t.point).is_some())
            {
                return false;
            }
        }
        for &p in &group.rug {
            if (0..2)
                .map(|d| step(p, d))
                .any(|q| group.rug.contains(&q) && self.floor.edge_between(p, q).is_some())
            {
                return false;
            }
        }
        let reached = reachable(self.room.entrance.point, &self.links, &blocked);
        if reached.len() + blocked.len() != self.baseline.len() {
            return false;
        }
        for i in 0..group.fixtures.len() {
            use ActivityRole::*;
            let s = &group.fixtures[i];
            let operator = group.operating_seat(s).unwrap_or(s);
            let (p, facing) = (operator.point, operator.facing);
            let options: &[u8] = match operator.role {
                PianoLeft | PianoRight | FileCabinet | Bookcase | DiningTable => &[0],
                DeskChair | ComputerDesk => &[2, 1, 3, 0],
                _ => &[0, 1, 3, 2],
            };
            let Some(approach) = options.iter().map(|d| step(p, facing + *d)).find(|q| {
                inside(q) && reached.contains(q) && self.floor.edge_between(p, *q).is_none()
            }) else {
                return false;
            };
            group.fixtures[i].approach = approach;
        }
        true
    }

    fn best(&self, template: Template, previous: &[ActivityGroup]) -> Option<ActivityGroup> {
        let mut positions = Vec::new();
        for &p in &self.room.cells {
            for turn in 0..4 {
                let g = template.place(self.room.entrance, p, turn);
                let separation = g
                    .fixtures
                    .iter()
                    .flat_map(|s| {
                        self.seats
                            .iter()
                            .map(move |q| s.point.x.abs_diff(q.x) + s.point.y.abs_diff(q.y))
                    })
                    .min()
                    .unwrap_or(0);
                let choice = sample(self.seed, 0x681c_9173 + u64::from(turn), p.x, p.y);
                positions.push(((std::cmp::Reverse(separation), choice, p, turn), g));
            }
        }
        positions.sort_unstable_by_key(|(rank, _)| *rank);
        positions
            .into_iter()
            .map(|(_, g)| g)
            .find_map(|mut g| self.place(&mut g, previous).then_some(g))
    }

    /// The conversation rug follows the actual sofa and coffee table. Prefer a
    /// strip of bare timber between activities, then the longer supported rug.
    fn conversation_rug(
        &self,
        seating: &[SeatingGroup],
        activities: &[ActivityGroup],
    ) -> Option<(usize, SeatingRug)> {
        if self.room.cells.len() < 30 || !activities.iter().any(|g| !g.rug.is_empty()) {
            return None;
        }
        let (index, main) = seating.iter().enumerate().find(|(_, g)| {
            g.rug.is_none()
                && g.television.is_some()
                && g.seats.len() == 2
                && self.room.cells.binary_search(&g.seats[0]).is_ok()
        })?;
        let secondary: BTreeSet<_> = activities
            .iter()
            .flat_map(|g| {
                g.rug
                    .iter()
                    .copied()
                    .chain(g.fixtures.iter().flat_map(|s| [s.point, s.approach]))
            })
            .collect();
        let coffee = main.coffee_table.map(|s| s.point);
        let (dx, dy) = SIDES[usize::from(main.facing)];
        let mut candidates = Vec::new();
        for start in [0, 1] {
            for depth in [2, 3] {
                let cells: Vec<_> = (start..start + depth)
                    .flat_map(|n| {
                        main.seats
                            .iter()
                            .map(move |p| Point::new(p.x + n * dx, p.y + n * dy))
                    })
                    .collect();
                if cells.iter().any(|p| {
                    self.room.cells.binary_search(p).is_err()
                        || self.rug_clearance.contains(p)
                        || self.rugs.contains(p)
                        || secondary.contains(p)
                        || !(self.baseline.contains(p)
                            || main.seats.contains(p)
                            || Some(*p) == coffee)
                        || (0..2)
                            .map(|d| step(*p, d))
                            .any(|q| cells.contains(&q) && self.floor.edge_between(*p, q).is_some())
                }) {
                    continue;
                }
                let separated = cells
                    .iter()
                    .all(|&p| (0..4).all(|d| !secondary.contains(&step(p, d))));
                let under_table = coffee.is_some_and(|p| cells.contains(&p));
                candidates.push(((separated, depth, under_table, start == 0), cells));
            }
        }
        candidates
            .into_iter()
            .max_by_key(|(rank, _)| *rank)
            .map(|(_, cells)| {
                (
                    index,
                    SeatingRug {
                        cells,
                        facing: main.facing,
                    },
                )
            })
    }

    /// Reuse in-unit kitchen shelving first. A new cupboard backs onto an
    /// opaque wall and preserves the operating side of the original dish counter.
    fn pantry(
        &self,
        seed: u64,
        b: &BuildingPlan,
        activities: &[ActivityGroup],
        carpet: Option<&SeatingRug>,
    ) -> Option<KitchenCupboard> {
        let meal = activities.iter().find(|g| g.kind == ActivityKind::Dining)?;
        let unit = b
            .dwellings
            .iter()
            .find(|u| u.entrance == self.room.entrance)?;
        let kitchen: BTreeSet<_> = unit
            .cells
            .iter()
            .copied()
            .filter(|&p| self.floor.cell(p) == Some(Cell::Room(RoomKind::Kitchen)))
            .collect();
        let supports: Vec<_> = self
            .floor
            .props
            .iter()
            .filter(|s| kitchen.contains(&s.point))
            .collect();
        let counters: Vec<_> = supports
            .iter()
            .filter(|s| s.role == PropRole::Counter)
            .map(|s| s.point)
            .collect();
        if counters.is_empty() {
            return None;
        }
        let blocked: BTreeSet<_> = activities
            .iter()
            .flat_map(|g| g.fixtures.iter().map(|s| s.point))
            .collect();
        let reached = reachable(unit.entrance.point, &self.links, &blocked);
        let exposed: BTreeSet<_> = activities
            .iter()
            .flat_map(|g| {
                g.rug
                    .iter()
                    .copied()
                    .chain(g.fixtures.iter().map(|s| s.approach))
            })
            .chain(carpet.into_iter().flat_map(|r| r.cells.iter().copied()))
            .collect();
        let working = |p, facing| {
            let q = step(p, facing);
            reached.contains(&q)
                && (kitchen.contains(&q) || self.room.cells.binary_search(&q).is_ok())
                && self.floor.edge_between(p, q).is_none()
                && !exposed.contains(&q)
        };
        let distance = |a: Point, b: Point| a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
        let cupboard = |point, facing, added| KitchenCupboard {
            entrance: unit.entrance,
            point,
            facing,
            approach: step(point, facing),
            added,
        };
        if let Some(s) = supports
            .iter()
            .filter(|s| s.role == PropRole::Shelf && working(s.point, s.facing))
            .min_by_key(|s| (distance(s.point, meal.anchor), s.point))
        {
            return Some(cupboard(s.point, s.facing, false));
        }
        if supports.iter().any(|s| s.role == PropRole::Shelf) {
            return None;
        }
        let mut options = Vec::new();
        for p in kitchen
            .iter()
            .copied()
            .filter(|p| reached.contains(p) && !self.reserved.contains(p) && !exposed.contains(p))
        {
            for facing in 0..4 {
                let q = step(p, facing);
                let wall = step(p, facing + 2);
                if !working(p, facing)
                    || !self.wall(p, facing)
                    || self.rug_clearance.contains(&q)
                    || b.curtain_bay(seed, self.floor, wall)
                        .is_some_and(|bay| bay.inside == p)
                {
                    continue;
                }
                let rank = (
                    !kitchen.contains(&q),
                    counters.iter().map(|&s| distance(p, s)).min(),
                    distance(q, meal.anchor),
                    sample(self.seed, 0x680c_aa01 + u64::from(facing), p.x, p.y),
                    p,
                    facing,
                );
                options.push((rank, cupboard(p, facing, true)));
            }
        }
        options.sort_unstable_by_key(|(rank, _)| *rank);
        options.into_iter().map(|(_, s)| s).find(|s| {
            let mut occupied = blocked.clone();
            occupied.insert(s.point);
            reachable(unit.entrance.point, &self.links, &occupied).len() + 1 == reached.len()
        })
    }
}

#[derive(Clone, Copy)]
enum Program {
    Study,
    Dining,
    Music,
    DiningMusic,
}

fn program(seed: u64, room: &UpperRoom) -> Option<Program> {
    if room.program != UpperProgram::ShopSitting
        || room.cells.len() < 12
        || !room.activities.is_empty()
    {
        return None;
    }
    let draw = sample(
        seed,
        0x6801_4253 ^ room.level as u64,
        room.entrance.point.x,
        room.entrance.point.y,
    ) % 100;
    // A large room with daylight can carry a full second work zone; a broad,
    // enclosed parlor can instead accommodate music alongside its meals.
    if room.cells.len() >= 42 && draw >= 40 {
        if room.frontage.as_ref().is_some_and(|b| !b.is_empty()) {
            return Some(Program::Study);
        }
        return Some(Program::DiningMusic);
    }
    match draw {
        0..=26 => Some(Program::Study),
        27..=61 | 75..=85 => Some(Program::Dining),
        62..=74 => Some(Program::Music),
        _ => None,
    }
}

impl Program {
    fn groups(self, fit: &RoomFit) -> Vec<ActivityGroup> {
        let roomy = fit.room.cells.len() >= 36;
        let rug = roomy || fit.seed.is_multiple_of(3);
        let dining = |other: &[ActivityGroup]| {
            use DiningSeats::*;
            // A dedicated meal zone can carry four places. A combined music and
            // dining room instead keeps a side of its table open to the aisle.
            let extended = other.is_empty() && fit.room.cells.len() >= 20;
            let long_first = !fit.seed.is_multiple_of(4);
            let four = if long_first {
                [FourAlong, FourAround]
            } else {
                [FourAround, FourAlong]
            };
            four.into_iter()
                .filter(|_| extended)
                .chain([Three, OppositePair, CornerPair])
                .find_map(|chairs| {
                    if rug && let Some(g) = fit.best(Template::Dining { chairs, rug: true }, other)
                    {
                        return Some(g);
                    }
                    fit.best(Template::Dining { chairs, rug: false }, other)
                })
        };
        let music =
            |ends, other: &[ActivityGroup]| fit.best(Template::Music { bookcases: ends }, other);
        match self {
            Self::Study => [(true, 4), (true, 2), (false, 2), (false, 0)]
                .into_iter()
                .find_map(|(second_desk, rug_depth)| {
                    fit.best(
                        Template::Study {
                            second_desk,
                            rug_depth,
                        },
                        &[],
                    )
                })
                .or_else(|| dining(&[]))
                .into_iter()
                .collect(),
            Self::Dining => dining(&[]).into_iter().collect(),
            Self::Music => (0..=2)
                .rev()
                .find_map(|ends| music(ends, &[]))
                .or_else(|| dining(&[]))
                .into_iter()
                .collect(),
            Self::DiningMusic => {
                // The wall for a keyboard is scarcer than the floor for the table.
                // Reserve it first and verify both groups' operating squares as one.
                for ends in (0..=2).rev() {
                    if let Some(piano) = music(ends, &[])
                        && let Some(table) = dining(std::slice::from_ref(&piano))
                    {
                        return vec![table, piano];
                    }
                }
                dining(&[]).into_iter().collect()
            }
        }
    }
}

pub(crate) fn furnish(seed: u64, version: u32, b: &mut BuildingPlan) {
    let Some(levels) = b.resolved_storeys.as_deref() else {
        return;
    };
    let mut fits = Vec::new();
    let mut supplied = BTreeSet::new();
    for (&z, rooms) in &levels.upper_home {
        let eligible: Vec<_> = rooms
            .iter()
            .enumerate()
            .filter_map(|(i, r)| program(seed, r).map(|p| (i, r, p)))
            .collect();
        if eligible.is_empty() {
            continue;
        }
        let Some(floor) = levels.floor(z) else {
            continue;
        };
        let plants = houseplants(seed, version, b, floor);
        let art = room_dressings(seed, version, b, floor);
        for (index, room, selection) in eligible {
            let household = sample(
                seed,
                0x681f_5a37 ^ z as u64,
                room.entrance.point.x,
                room.entrance.point.y,
            );
            if let Some(fit) = RoomFit::new(household, b, levels, floor, room, &art, &plants) {
                let groups = selection.groups(&fit);
                if !groups.is_empty() {
                    let carpet = levels
                        .seating
                        .get(&z)
                        .and_then(|s| fit.conversation_rug(s, &groups));
                    let pantry = (!supplied.contains(&room.entrance))
                        .then(|| fit.pantry(seed, b, &groups, carpet.as_ref().map(|(_, r)| r)))
                        .flatten();
                    if pantry.is_some() {
                        supplied.insert(room.entrance);
                    }
                    fits.push((z, index, groups, carpet, pantry));
                }
            }
        }
    }
    let Some(levels) = b.resolved_storeys.as_deref_mut() else {
        return;
    };
    for (z, index, groups, carpet, pantry) in fits {
        let Some(floor) = levels.floors.iter_mut().find(|f| f.level == z) else {
            continue;
        };
        for g in &groups {
            floor.props.extend(g.fixtures.iter().map(|s| PropSlot {
                point: s.point,
                role: s.role.prop_role(),
                facing: s.facing,
            }));
        }
        if let Some(s) = pantry.filter(|s| s.added) {
            floor.props.push(PropSlot {
                point: s.point,
                role: PropRole::Shelf,
                facing: s.facing,
            });
        }
        floor.props.sort_unstable_by_key(|s| s.point);
        if let Some((seat_index, rug)) = carpet
            && let Some(seat) = levels
                .seating
                .get_mut(&z)
                .and_then(|seats| seats.get_mut(seat_index))
        {
            seat.rug = Some(rug);
        }
        if let Some(room) = levels
            .upper_home
            .get_mut(&z)
            .and_then(|rooms| rooms.get_mut(index))
        {
            room.activities = groups;
            room.pantry = pantry;
        }
    }
}
