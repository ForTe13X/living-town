//! Fit a visitor waiting group to a reception already signed by its hotel program.

use std::collections::{BTreeSet, VecDeque};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot,
    furnishing::{
        kitchen::room::Reservations,
        seating::{SeatForm, SeatingGroup, SeatingRug},
    },
    sample,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum LobbyZone {
    Reception,
    Waiting,
    Passage,
}

/// The grade waiting group and its low surfaces, fitted beside an existing reception.
pub fn public_waiting(building: &BuildingPlan) -> Option<&SeatingGroup> {
    if building.kind != BuildingKind::Hotel {
        return None;
    }
    building.resolved_storeys.as_ref()?.seating.get(&0)?.first()
}

pub(crate) fn fit_public_waiting(
    seed: u64,
    building: &mut BuildingPlan,
    zone: impl Fn(Point) -> Option<LobbyZone>,
) {
    let Some(storeys) = building.resolved_storeys.as_ref() else {
        return;
    };
    let Some(floor) = storeys.floor(0) else {
        return;
    };
    let reservations = Reservations::new(building, storeys, floor);
    let public: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|c| c.kind.walkable() && zone(c.point).is_some())
        .map(|c| c.point)
        .collect();
    let open: BTreeSet<_> = public.difference(&reservations.occupied).copied().collect();
    let start = building.door;
    let reachable = reach(floor, &open, start, false);
    let mut reception = Vec::new();
    for &desk in &floor.props {
        if desk.role == PropRole::Counter && zone(desk.point) == Some(LobbyZone::Reception) {
            let sides = [
                step(desk.point, desk.facing),
                step(desk.point, desk.facing + 2),
            ];
            if sides
                .iter()
                .all(|&p| reachable.contains(&p) && floor.edge_between(desk.point, p).is_none())
            {
                reception.push(sides);
            }
        }
    }
    if reception.len() < 2 {
        return;
    }
    let mut goals: BTreeSet<_> = storeys
        .stairs
        .iter()
        .filter(|stairs| stairs.lower.level == 0)
        .map(|stairs| stairs.lower.point)
        .collect();
    if goals.is_empty() || !goals.is_subset(&reachable) {
        return;
    }
    goals.extend(reception.iter().flatten().copied());
    goals.extend(
        floor
            .edges
            .iter()
            .filter(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
            .flat_map(|edge| [edge.a, edge.b])
            .filter(|p| reachable.contains(p)),
    );
    let wide = reach(floor, &open, start, true);
    let wide_goals: BTreeSet<_> = goals.intersection(&wide).copied().collect();
    let waiting: BTreeSet<_> = reachable
        .into_iter()
        .filter(|&p| matches!(zone(p), Some(LobbyZone::Reception | LobbyZone::Waiting)))
        .collect();

    let on_waiting_floor = |p| waiting.contains(&p);
    let fixture = |p| waiting.contains(&p) && !reservations.protects_body(p);
    let mut candidates = Vec::new();
    for &left in &waiting {
        for facing in 0..4 {
            let right = step(left, facing + 1);
            let fronts = [left, right].map(|p| step(p, facing));
            let coffee = step(fronts[0], facing);
            if ![left, right, coffee].into_iter().all(fixture)
                || !fronts.into_iter().all(on_waiting_floor)
                || [
                    (left, right),
                    (left, fronts[0]),
                    (right, fronts[1]),
                    (fronts[0], fronts[1]),
                    (fronts[0], coffee),
                ]
                .into_iter()
                .any(|(a, b)| floor.edge_between(a, b).is_some())
            {
                continue;
            }
            let distance = reception
                .iter()
                .map(|[visitor, _]| manhattan(*visitor, left).min(manhattan(*visitor, right)))
                .min()
                .unwrap_or_default();
            if !(2..=10).contains(&distance) {
                continue;
            }
            let end_tables = [(left, facing + 3), (right, facing + 1)].map(|(seat, side)| {
                let end = step(seat, side);
                (fixture(end)
                    && on_waiting_floor(step(end, facing))
                    && floor.edge_between(seat, end).is_none()
                    && floor.edge_between(end, step(end, facing)).is_none())
                .then_some(end)
            });
            let backed = [left, right].into_iter().all(|p| {
                floor
                    .edge_between(p, step(p, facing + 2))
                    .is_some_and(|edge| {
                        matches!(edge.kind, FloorEdgeKind::Wall | FloorEdgeKind::Window)
                    })
            });
            let rank = (
                distance.abs_diff(5),
                end_tables == [None, None],
                !backed,
                sample(seed, 0x7751 + u64::from(facing), left.x, left.y),
            );
            candidates.push((rank, facing, [left, right], fronts, coffee, end_tables));
        }
    }
    candidates.sort_unstable_by_key(|candidate| candidate.0);
    let form = if waiting.len() >= 100 {
        SeatForm::Sofa
    } else {
        SeatForm::PairedChairs
    };
    let fit = candidates
        .into_iter()
        .find_map(|(_, facing, seats, fronts, coffee, ends)| {
            for side_table in ends.into_iter().flatten().map(Some).chain([None]) {
                let mut clear = open.clone();
                for p in seats.into_iter().chain([coffee]).chain(side_table) {
                    clear.remove(&p);
                }
                let connected = reach(floor, &clear, start, false);
                if !fronts.into_iter().all(|p| connected.contains(&p))
                    || side_table.is_some_and(|p| !connected.contains(&step(p, facing)))
                    || !goals.is_subset(&connected)
                    || !wide_goals.is_subset(&reach(floor, &clear, start, true))
                {
                    continue;
                }
                return Some(SeatingGroup {
                    seats: seats.to_vec(),
                    facing,
                    form,
                    side_table,
                    rug: Some(SeatingRug {
                        cells: seats.into_iter().chain(fronts).collect(),
                        facing,
                    }),
                    television: None,
                    coffee_table: Some(slot(coffee, (facing + 2) % 4, PropRole::Table)),
                    variant: sample(seed, 0x7752, start.x, start.y) as u8,
                });
            }
            None
        });
    let Some(group) = fit else {
        return;
    };
    let props = group
        .seats
        .iter()
        .map(|&p| slot(p, group.facing, PropRole::Chair))
        .chain(group.coffee_table)
        .chain(
            group
                .side_table
                .map(|p| slot(p, group.facing, PropRole::Table)),
        );
    let Some(storeys) = building.resolved_storeys.as_mut() else {
        return;
    };
    let Some(floor) = storeys.floors.iter_mut().find(|f| f.level == 0) else {
        return;
    };
    floor.props.extend(props);
    floor.props.sort_unstable_by_key(|slot| slot.point);
    building.props.clone_from(&floor.props);
    storeys.seating.insert(0, vec![group]);
}

fn slot(point: Point, facing: u8, role: PropRole) -> PropSlot {
    PropSlot {
        point,
        facing,
        role,
    }
}

fn step(p: Point, facing: u8) -> Point {
    let (dx, dy) = DIRECTIONS[usize::from(facing % 4)];
    Point::new(p.x + dx, p.y + dy)
}

fn manhattan(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn pass(floor: &FloorPlan, a: Point, b: Point) -> bool {
    floor
        .edge_between(a, b)
        .is_none_or(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
}

fn reach(floor: &FloorPlan, clear: &BTreeSet<Point>, start: Point, wide: bool) -> BTreeSet<Point> {
    if !clear.contains(&start) || !floor.cell(start).is_some_and(FloorCellKind::walkable) {
        return BTreeSet::new();
    }
    let mut reached = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(a) = queue.pop_front() {
        for facing in 0..4 {
            let b = step(a, facing);
            if reached.contains(&b) || !clear.contains(&b) || !pass(floor, a, b) {
                continue;
            }
            // In a two-metre route each traversed edge keeps a second clear lane.
            if wide
                && [facing + 1, facing + 3].into_iter().all(|side| {
                    let (c, d) = (step(a, side), step(b, side));
                    !clear.contains(&c)
                        || !clear.contains(&d)
                        || !pass(floor, a, c)
                        || !pass(floor, b, d)
                        || !pass(floor, c, d)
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
