//! Place useful furniture on the perimeter and in small groups around a shared work surface.
//! Every insertion preserves the walkable contacts of the cell that it occupies.
use crate::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, Passages, StairFlight},
};
use std::collections::{BTreeSet, VecDeque};

const PLACE: u64 = 0x4d60_af25_a2db_e130;

fn offset(p: Point, dx: i32, dy: i32) -> Point {
    Point::new(p.x + dx, p.y + dy)
}
fn neighbors(p: Point) -> [Point; 4] {
    [
        offset(p, 0, -1),
        offset(p, 1, 0),
        offset(p, 0, 1),
        offset(p, -1, 0),
    ]
}

// Both epochs reserve the physical treads and landings. Only the newer
// plans use the guard when testing detours around proposed furniture.
pub(super) fn fitting_guards(version: u32, stairs: &[StairFlight]) -> &[StairFlight] {
    if crate::regional::fit_stair_guards(version) {
        stairs
    } else {
        &[]
    }
}

pub(super) fn contacts_connected(
    routes: Passages<'_>,
    p: Point,
    occupied: &BTreeSet<Point>,
    removed: &BTreeSet<Point>,
) -> bool {
    let floor = routes.floor;
    let contacts: BTreeSet<_> = removed
        .iter()
        .flat_map(|&q| {
            neighbors(q)
                .into_iter()
                .filter(move |&n| routes.connected(q, n))
        })
        .filter(|q| {
            !removed.contains(q)
                && !occupied.contains(q)
                && floor.cell(*q).is_some_and(FloorCellKind::walkable)
        })
        .collect();
    let Some(&first) = contacts.first() else {
        return false;
    };
    let mut reached = BTreeSet::from([first]);
    let mut queue = VecDeque::from([first]);
    while let Some(at) = queue.pop_front() {
        if contacts.is_subset(&reached) {
            return true;
        }
        for n in neighbors(at) {
            // A local detour prevents introducing a long route around a bed or closet.
            if (n.x - p.x).abs().max((n.y - p.y).abs()) <= 6
                && !removed.contains(&n)
                && !occupied.contains(&n)
                && floor.cell(n).is_some_and(FloorCellKind::walkable)
                && routes.connected(at, n)
                && reached.insert(n)
            {
                queue.push_back(n);
            }
        }
    }
    false
}

fn add_closet(
    floor: &mut FloorPlan,
    stairs: &[StairFlight],
    region: &BTreeSet<Point>,
    reserved: &BTreeSet<Point>,
    occupied: &BTreeSet<Point>,
    seed: u64,
) {
    if region.len() < 22 {
        return;
    }
    // A two-cell closet against two existing walls. The third row/column is
    // an actual enclosing return wall with a one-cell door into the parent room.
    let mut corners: Vec<_> = region.iter().copied().collect();
    corners.sort_by_key(|p| sample(seed, PLACE, p.x, p.y));
    for origin in corners {
        for (dx, dy) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            for swap in [false, true] {
                let at = |u: i32, v: i32| {
                    if swap {
                        offset(origin, v * dx, u * dy)
                    } else {
                        offset(origin, u * dx, v * dy)
                    }
                };
                let storage = [at(0, 0), at(1, 0)];
                let door = at(1, 1);
                let walls = BTreeSet::from([at(0, 1), at(2, 0), at(2, 1)]);
                let footprint = [storage[0], storage[1], door, at(0, 1), at(2, 0), at(2, 1)];
                if ![at(-1, 0), at(-1, 1), at(0, -1), at(1, -1), at(2, -1)]
                    .into_iter()
                    .all(|p| floor.cell(p) == Some(FloorCellKind::Wall))
                    || !footprint.into_iter().chain([at(1, 2)]).all(|p| {
                        region.contains(&p) && !reserved.contains(&p) && !occupied.contains(&p)
                    })
                    || !contacts_connected(floor.passages(stairs), origin, occupied, &walls)
                {
                    continue;
                }
                for cell in &mut floor.cells {
                    if walls.contains(&cell.point) {
                        cell.kind = FloorCellKind::Wall;
                    } else if cell.point == door {
                        cell.kind = FloorCellKind::Door;
                    } else if storage.contains(&cell.point) {
                        cell.kind = FloorCellKind::Room(RoomKind::Storage);
                    }
                }
                let facing = neighbors(storage[0])
                    .iter()
                    .position(|p| *p == storage[1])
                    .unwrap_or(0) as u8;
                floor.props.push(PropSlot {
                    point: storage[0],
                    role: PropRole::Shelf,
                    facing,
                });
                return;
            }
        }
    }
}

fn program(kind: RoomKind) -> Option<(usize, &'static [PropRole])> {
    use PropRole::*;
    Some(match kind {
        RoomKind::Kitchen => (31, &[Counter, Counter, Table, Chair, Shelf]),
        RoomKind::Rest => (25, &[Shelf, Table, Chair, Lamp]),
        RoomKind::Living => (18, &[Table, Chair, Shelf, Chair, Lamp]),
        RoomKind::Bath => (16, &[Counter, Shelf]),
        RoomKind::Reading | RoomKind::Meeting | RoomKind::Staff => {
            (19, &[Table, Chair, Shelf, Chair])
        }
        RoomKind::Retail => (23, &[Shelf, Table, Shelf, Counter]),
        RoomKind::Storage => (22, &[Shelf, Shelf, Table]),
        RoomKind::Reception | RoomKind::Nursing => (19, &[Chair, Table, Chair, Shelf]),
        RoomKind::Ward | RoomKind::Examination => (18, &[Table, Chair, Shelf, Lamp]),
        RoomKind::Workshop | RoomKind::Service => (16, &[Table, Shelf, Counter]),
        RoomKind::Circulation => return None,
    })
}

fn add_group(
    floor: &mut FloorPlan,
    stairs: &[StairFlight],
    region: &BTreeSet<Point>,
    kind: RoomKind,
    seed: u64,
    protected: &mut BTreeSet<Point>,
    occupied: &mut BTreeSet<Point>,
) {
    let Some((density, roles)) = program(kind) else {
        return;
    };
    let present = floor
        .props
        .iter()
        .filter(|p| region.contains(&p.point))
        .count();
    let target = (region.len() * density).div_ceil(100);
    for i in 0..target.saturating_sub(present).min(20) {
        let role = roles[i % roles.len()];
        let anchor_role = match role {
            PropRole::Chair => PropRole::Table,
            PropRole::Lamp => PropRole::Cot,
            other => other,
        };
        let anchors: Vec<_> = floor
            .props
            .iter()
            .filter(|s| s.role == anchor_role && region.contains(&s.point))
            .map(|s| s.point)
            .collect();
        let mut candidates: Vec<_> = region
            .iter()
            .copied()
            .filter(|p| !protected.contains(p) && !occupied.contains(p))
            .collect();
        candidates.sort_by_key(|&p| {
            let bordering = neighbors(p).iter().any(|n| !region.contains(n));
            let nearest = anchors
                .iter()
                .map(|a| a.x.abs_diff(p.x) + a.y.abs_diff(p.y))
                .min()
                .unwrap_or(100);
            // Dining chairs sit beside their table. Rows of counters and shelves
            // continue along a wall. Beds and baths keep their central aisle.
            (
                role == PropRole::Chair && nearest > 2,
                !bordering,
                nearest.abs_diff(1),
                sample(seed, PLACE + i as u64, p.x, p.y),
            )
        });
        for p in candidates {
            let mut sides: Vec<_> = neighbors(p)
                .into_iter()
                .enumerate()
                .filter(|(_, n)| {
                    region.contains(n)
                        && !occupied.contains(n)
                        && floor.passages(stairs).connected(p, *n)
                })
                .collect();
            sides.sort_by_key(|(_, n)| {
                neighbors(*n)
                    .iter()
                    .filter(|q| region.contains(q) && !occupied.contains(q))
                    .count()
            });
            let Some((facing, stand)) = sides.pop() else {
                continue;
            };
            if !contacts_connected(floor.passages(stairs), p, occupied, &BTreeSet::from([p])) {
                continue;
            }
            floor.props.push(PropSlot {
                point: p,
                role,
                facing: facing as u8,
            });
            occupied.insert(p);
            protected.insert(stand);
            break;
        }
    }
}

pub(crate) fn furnish(
    seed: u64,
    version: u32,
    plan: &mut BuildingPlan,
    grade_partitions: bool,
    retain_upper_contacts: bool,
) {
    let Some(storeys) = plan.resolved_storeys.as_mut() else {
        return;
    };
    let guards = fitting_guards(version, &storeys.stairs);
    for floor in &mut storeys.floors {
        let mut reserved = BTreeSet::from([plan.supply, plan.door]);
        for stair in &storeys.stairs {
            if [stair.upper.level, stair.lower.level].contains(&floor.level) {
                reserved.extend(stair.treads);
                reserved.extend([stair.upper.point, stair.lower.point]);
            }
        }
        for edge in &floor.edges {
            if matches!(edge.kind, FloorEdgeKind::Door { .. }) {
                reserved.extend([edge.a, edge.b]);
            }
        }
        for c in &floor.cells {
            if c.kind == FloorCellKind::Door {
                reserved.extend(neighbors(c.point));
            }
        }
        let mut occupied: BTreeSet<_> = floor.props.iter().map(|p| p.point).collect();
        for prop in &floor.props {
            reserved.insert(neighbors(prop.point)[usize::from(prop.facing) % 4]);
            // The drawn end of a cot may face a wall. Preserve a real adjacent
            // square before adding a secondary desk, shelf or closet to the room.
            if retain_upper_contacts
                && floor.level > 0
                && let Some(stand) = (0..4)
                    .map(|turn| neighbors(prop.point)[(usize::from(prop.facing) + turn) % 4])
                    .find(|q| {
                        !occupied.contains(q)
                            && floor.cell(*q).is_some_and(FloorCellKind::walkable)
                            && floor.edge_between(prop.point, *q).is_none()
                    })
            {
                reserved.insert(stand);
            }
        }
        let mut remaining: BTreeSet<_> = floor
            .cells
            .iter()
            .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
            .map(|c| c.point)
            .collect();
        while let Some(&p) = remaining.first() {
            let mut region = floor.room_region(p, |_| true);
            for q in &region {
                remaining.remove(q);
            }
            let Some(FloorCellKind::Room(kind)) = floor.cell(p) else {
                unreachable!()
            };
            if matches!(kind, RoomKind::Rest | RoomKind::Living)
                && (floor.level > 0 || grade_partitions)
                && !sample(seed, PLACE, p.x, p.y).is_multiple_of(3)
            {
                let before = floor.props.len();
                add_closet(floor, guards, &region, &reserved, &occupied, seed);
                if let Some(s) = floor.props.get(before) {
                    occupied.insert(s.point);
                    reserved.insert(neighbors(s.point)[usize::from(s.facing)]);
                    region.retain(|q| floor.cell(*q) == Some(FloorCellKind::Room(kind)));
                    for &q in &region {
                        if neighbors(q)
                            .iter()
                            .any(|&n| floor.cell(n) == Some(FloorCellKind::Door))
                        {
                            reserved.insert(q);
                        }
                    }
                }
            }
            if kind == RoomKind::Ward {
                let beds: Vec<_> = floor
                    .props
                    .iter()
                    .filter(|s| s.role == PropRole::Cot && region.contains(&s.point))
                    .map(|s| s.point)
                    .collect();
                if let [a, b] = beds.as_slice() {
                    // Leave the span between parallel bed heads and feet clear
                    // for the privacy rail and passage from either aisle.
                    reserved.extend(region.iter().copied().filter(|p| {
                        (a.x == b.x
                            && p.x.abs_diff(a.x) <= 1
                            && (a.y.min(b.y) + 1..a.y.max(b.y)).contains(&p.y))
                            || (a.y == b.y
                                && p.y.abs_diff(a.y) <= 1
                                && (a.x.min(b.x) + 1..a.x.max(b.x)).contains(&p.x))
                    }));
                }
            }
            add_group(
                floor,
                guards,
                &region,
                kind,
                seed,
                &mut reserved,
                &mut occupied,
            );
        }
        floor.props.sort_unstable_by_key(|p| p.point);
    }
    for d in &mut plan.dwellings {
        if let Some(f) = storeys.floor(d.entrance.level) {
            d.cells
                .retain(|p| f.cell(*p).is_some_and(FloorCellKind::walkable));
        }
    }
    if let Some(grade) = storeys.floor(0) {
        plan.props.clone_from(&grade.props);
        plan.room_tiles
            .retain_mut(|(p, kind)| match grade.cell(*p) {
                Some(FloorCellKind::Room(k)) => {
                    *kind = k;
                    true
                }
                Some(FloorCellKind::Door) => {
                    *kind = RoomKind::Circulation;
                    true
                }
                _ => false,
            });
    }
}
