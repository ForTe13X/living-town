//! Fit a maintenance deck to the occupied cap and existing stair core.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{BuildingKind, BuildingPlan, Point, RoomKind};

use super::{
    FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan, StairFlight, StoreyPosition,
    cardinal,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoofUnitKind {
    Exhaust,
    Stack,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoofUnit {
    pub point: Point,
    pub service: Point,
    pub kind: RoofUnitKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoofStairHead {
    /// Cardinal direction from the lower landing to the roof arrival.
    pub axis: [i32; 2],
    pub opening: [Point; 3],
    /// Unobstructed roof cell immediately beyond the upper landing.
    pub exit: Point,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoofService {
    pub deck: FloorPlan,
    pub stair: StairFlight,
    pub head: RoofStairHead,
    /// Sorted paver cells joining the arrival to every equipment contact and drain.
    pub walk: Vec<Point>,
    pub units: Vec<RoofUnit>,
    pub drain: Point,
}

pub fn fit(building: &BuildingPlan) -> Option<RoofService> {
    if building.kind != BuildingKind::Apartment || building.storeys < 7 {
        return None;
    }
    let roof_level = i8::try_from(building.storeys).ok()?;
    let top = roof_level - 1;
    let stack = building.resolved_storeys.as_deref()?;
    let floor = stack.floor(top)?;
    let last = stack
        .stairs
        .iter()
        .find(|flight| flight.upper.level == top && flight.lower.level == top - 1)?;
    let landing = last.upper.point;
    let lower = last.lower.point;
    let private: BTreeSet<_> = building
        .dwellings
        .iter()
        .filter(|dwelling| dwelling.entrance.level == top)
        .flat_map(|dwelling| dwelling.cells.iter().copied())
        .collect();
    let common = |point| {
        matches!(
            floor.cell(point),
            Some(FloorCellKind::Room(
                RoomKind::Circulation | RoomKind::Service
            ))
        ) && !private.contains(&point)
            && !floor.props.iter().any(|prop| prop.point == point)
            && !stack.domestic_blocks_at(top, point)
    };
    if !common(landing)
        || !routes(landing, |a, b| {
            common(b) && floor.edge_between(a, b).is_none()
        })
        .contains_key(&lower)
    {
        return None;
    }

    let axis = [last.treads[0].x - lower.x, last.treads[0].y - lower.y];
    if axis[0].abs() + axis[1].abs() != 1
        || last.treads != [1, 2, 3].map(|step| offset(lower, axis, step))
        || landing != offset(lower, axis, 4)
    {
        return None;
    }
    let exit = offset(landing, axis, 1);
    let cap: BTreeSet<_> = floor.cells.iter().map(|cell| cell.point).collect();
    let inset: BTreeSet<_> = cap
        .iter()
        .copied()
        .filter(|&point| cardinal(point).into_iter().all(|next| cap.contains(&next)))
        .collect();
    if ![lower, landing, exit]
        .into_iter()
        .chain(last.treads)
        .all(|point| inset.contains(&point))
        || !last
            .treads
            .iter()
            .all(|&point| floor.cell(point) == Some(FloorCellKind::Opening))
    {
        return None;
    }

    let mut edges = Vec::new();
    let side = [-axis[1], axis[0]];
    for point in last.treads.into_iter().chain([landing]) {
        for sign in [-1, 1] {
            edges.push(FloorEdge::new(
                point,
                offset(point, side, sign),
                FloorEdgeKind::Wall,
            ));
        }
    }
    edges.sort_unstable();

    let roof_walk = |a, b| {
        inset.contains(&b)
            && !last.treads.contains(&b)
            && (a != landing || b == exit)
            && (b != landing || a == exit)
    };
    let base_routes = routes(landing, roof_walk);
    let aligned = |point| {
        matches!(
            floor.cell(point),
            Some(FloorCellKind::Room(
                RoomKind::Bath | RoomKind::Kitchen | RoomKind::Service | RoomKind::Staff
            ))
        ) && [lower, landing, exit]
            .into_iter()
            .chain(last.treads)
            .all(|protected| distance(point, protected) >= 2)
    };
    let mut units = Vec::<RoofUnit>::new();
    for kind in [RoofUnitKind::Exhaust, RoofUnitKind::Stack] {
        let mut candidates = Vec::new();
        for &point in base_routes.keys().filter(|&&point| aligned(point)) {
            if units
                .iter()
                .any(|unit| distance(unit.point, point) < 2 || unit.service == point)
            {
                continue;
            }
            let available = routes(landing, |a, b| {
                roof_walk(a, b) && b != point && units.iter().all(|unit| unit.point != b)
            });
            if available.len() + units.len() + 1 != base_routes.len() {
                continue;
            }
            let preferred = match kind {
                RoofUnitKind::Exhaust => {
                    floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Bath))
                }
                RoofUnitKind::Stack => {
                    floor.cell(point) != Some(FloorCellKind::Room(RoomKind::Bath))
                }
            };
            for service in cardinal(point) {
                if available.contains_key(&service) && service != landing && service != exit {
                    let distance = units.first().map_or(0, |unit| distance(unit.point, point));
                    let travel = path(&available, service).len();
                    candidates.push((
                        (!preferred, distance, travel, point, service),
                        RoofUnit {
                            point,
                            service,
                            kind,
                        },
                    ));
                }
            }
        }
        if let Some((_, unit)) = candidates.into_iter().min_by_key(|&(rank, _)| rank) {
            units.push(unit);
        }
    }
    if units.is_empty() {
        return None;
    }

    let available = routes(landing, |a, b| {
        roof_walk(a, b) && units.iter().all(|unit| unit.point != b)
    });
    let drain = available
        .keys()
        .copied()
        .filter(|&point| {
            distance(point, exit) >= 3
                && cardinal(point)
                    .into_iter()
                    .filter(|p| !inset.contains(p))
                    .count()
                    == 1
                && units
                    .iter()
                    .all(|unit| distance(point, unit.point) >= 2 && point != unit.service)
        })
        .min_by_key(|&point| (path(&available, point).len(), point))?;
    let walk: BTreeSet<_> = units
        .iter()
        .map(|unit| unit.service)
        .chain([drain])
        .flat_map(|point| path(&available, point))
        .collect();
    let cells = cap
        .into_iter()
        .map(|point| FloorCell {
            point,
            kind: if last.treads.contains(&point) {
                FloorCellKind::Opening
            } else if available.contains_key(&point) {
                FloorCellKind::Room(RoomKind::Service)
            } else {
                FloorCellKind::Wall
            },
        })
        .collect();

    let service = RoofService {
        stair: StairFlight {
            lower: StoreyPosition {
                point: lower,
                level: top,
            },
            upper: StoreyPosition {
                point: landing,
                level: roof_level,
            },
            treads: last.treads,
        },
        head: RoofStairHead {
            axis,
            opening: last.treads,
            exit,
        },
        deck: FloorPlan {
            level: roof_level,
            edges,
            cells,
            props: Vec::new(),
        },
        walk: walk.into_iter().collect(),
        units,
        drain,
    };
    if let Some(existing) = stack.floor(roof_level)
        && (*existing != service.deck || !stack.stairs.contains(&service.stair))
    {
        return None;
    }
    Some(service)
}

fn offset(point: Point, [x, y]: [i32; 2], count: i32) -> Point {
    Point::new(point.x + x * count, point.y + y * count)
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn routes(start: Point, passable: impl Fn(Point, Point) -> bool) -> BTreeMap<Point, Option<Point>> {
    let mut reached = BTreeMap::from([(start, None)]);
    let mut pending = VecDeque::from([start]);
    while let Some(point) = pending.pop_front() {
        for next in cardinal(point) {
            if passable(point, next)
                && let std::collections::btree_map::Entry::Vacant(entry) = reached.entry(next)
            {
                entry.insert(Some(point));
                pending.push_back(next);
            }
        }
    }
    reached
}

fn path(reached: &BTreeMap<Point, Option<Point>>, end: Point) -> Vec<Point> {
    let mut walk = vec![end];
    let mut at = end;
    while let Some(previous) = reached[&at] {
        walk.push(previous);
        at = previous;
    }
    walk
}
