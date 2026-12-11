//! Enclose a service passage only when its public neighbors stay connected.
use std::collections::{BTreeSet, VecDeque};

use super::{
    HotelKitchenStation, HotelSite,
    plate::{KITCHEN_SERVICE_THRESHOLD, REAR_SERVICE_THRESHOLD},
};
use crate::{
    BuildingPlan, Point, PropRole, RoomKind,
    furnishing::service_landing::{self, ServiceLandingKind},
    storeys::{FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HotelServiceCorridor {
    pub rear_door: Point,
    pub kitchen_door: Point,
    /// From the rear threshold toward the kitchen, axial cell first.
    pub rows: Vec<[Point; 2]>,
    pub partitions: Vec<FloorEdge>,
}

impl HotelServiceCorridor {
    pub fn contains(&self, point: Point) -> bool {
        self.rows.iter().any(|row| row.contains(&point))
    }
}

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
type EdgeKey = (Point, Point);

fn shift(p: Point, (dx, dy): (i32, i32), length: i32) -> Point {
    Point::new(p.x + dx * length, p.y + dy * length)
}

fn edge_key(a: Point, b: Point) -> EdgeKey {
    (a.min(b), a.max(b))
}

pub(super) fn fit(site: HotelSite, plan: &mut BuildingPlan) -> Option<HotelServiceCorridor> {
    let (rear, outside) = REAR_SERVICE_THRESHOLD;
    let (kitchen, kitchen_hall) = KITCHEN_SERVICE_THRESHOLD;
    let (rear_door, outside) = (site.world(rear), site.world(outside));
    let (kitchen_door, kitchen_hall) = (site.world(kitchen), site.world(kitchen_hall));
    let handoff = |plan: &BuildingPlan| {
        service_landing::fit(
            plan,
            ServiceLandingKind::HotelService,
            rear_door,
            outside,
            |slot| {
                slot.role == PropRole::Counter
                    && site.kitchen_station(slot.point) == Some(HotelKitchenStation::Prep)
            },
        )
    };
    let original_handoff = handoff(plan)?;
    let [main, wing] = original_handoff.landing;
    let lateral = (wing.x - main.x, wing.y - main.y);
    let [dx, dy] = original_handoff.inward;
    let span = (kitchen_hall.x - rear_door.x) * dx + (kitchen_hall.y - rear_door.y) * dy;
    if span < 3 || shift(rear_door, (dx, dy), span) != kitchen_hall {
        return None;
    }

    let storeys = plan.resolved_storeys.as_deref_mut()?;
    let grade = storeys.floors.iter_mut().find(|floor| floor.level == 0)?;
    let doors = [(rear_door, outside), (kitchen_door, kitchen_hall)]
        .map(|(anchor, neighbor)| FloorEdge::new(anchor, neighbor, FloorEdgeKind::Door { anchor }));
    if doors
        .iter()
        .any(|d| grade.edge_between(d.a, d.b) != Some(d))
    {
        return None;
    }

    let rows: Vec<_> = (0..=span)
        .map(|i| {
            let axial = shift(rear_door, (dx, dy), i);
            [axial, shift(axial, lateral, 1)]
        })
        .collect();
    let corridor: BTreeSet<_> = rows.iter().flatten().copied().collect();
    let occupied: BTreeSet<_> = grade.props.iter().map(|slot| slot.point).collect();
    let room = FloorCellKind::Room(RoomKind::Circulation);
    if corridor
        .iter()
        .any(|&p| grade.cell(p) != Some(room) || occupied.contains(&p))
        || storeys.stairs.iter().any(|flight| {
            (flight.lower.level == 0 || flight.upper.level == 0)
                && [flight.lower.point, flight.upper.point]
                    .into_iter()
                    .chain(flight.treads)
                    .any(|p| corridor.contains(&p))
        })
        || grade.props.iter().any(|slot| {
            let working = shift(slot.point, SIDES[usize::from(slot.facing)], 1);
            corridor.contains(&working) && grade.edge_between(slot.point, working).is_none()
        })
    {
        return None;
    }
    if rows
        .iter()
        .any(|&[a, b]| grade.edge_between(a, b).is_some())
        || rows.windows(2).any(|pair| {
            pair[0]
                .into_iter()
                .zip(pair[1])
                .any(|(a, b)| grade.edge_between(a, b).is_some())
        })
    {
        return None;
    }

    let partitions = partitions(grade, &corridor, doors)?;
    if partitions.is_empty() || !preserves_rooms(grade, &corridor, &occupied, &doors, &partitions) {
        return None;
    }

    let mut edges = grade.edges.clone();
    edges.extend(partitions.iter().copied());
    edges.sort_unstable_by_key(|edge| (edge.a, edge.b));
    let original_edges = std::mem::replace(&mut grade.edges, edges);
    if handoff(plan) != Some(original_handoff) {
        let Some(grade) = plan
            .resolved_storeys
            .as_deref_mut()
            .and_then(|storeys| storeys.floors.iter_mut().find(|floor| floor.level == 0))
        else {
            unreachable!("same fitted hotel floor")
        };
        grade.edges = original_edges;
        return None;
    }

    Some(HotelServiceCorridor {
        rear_door,
        kitchen_door,
        rows,
        partitions,
    })
}

fn partitions(
    grade: &FloorPlan,
    corridor: &BTreeSet<Point>,
    doors: [FloorEdge; 2],
) -> Option<Vec<FloorEdge>> {
    let mut partitions = Vec::new();
    for &inside in corridor {
        for side in SIDES {
            let outside = shift(inside, side, 1);
            if corridor.contains(&outside) {
                continue;
            }
            match grade.edge_between(inside, outside) {
                Some(edge) if doors.contains(edge) => {}
                Some(edge) if matches!(edge.kind, FloorEdgeKind::Wall | FloorEdgeKind::Window) => {}
                None if grade.cell(outside).is_some_and(FloorCellKind::walkable) => {
                    partitions.push(FloorEdge::new(inside, outside, FloorEdgeKind::Wall));
                }
                _ => return None,
            }
        }
    }
    Some(partitions)
}

// Compare every baseline component. The existing service doors are closed for
// both searches, so the result never depends on crossing the kitchen boundary.
fn preserves_rooms(
    grade: &FloorPlan,
    corridor: &BTreeSet<Point>,
    occupied: &BTreeSet<Point>,
    doors: &[FloorEdge; 2],
    partitions: &[FloorEdge],
) -> bool {
    let available: BTreeSet<_> = grade
        .cells
        .iter()
        .filter(|cell| cell.kind.walkable() && !occupied.contains(&cell.point))
        .map(|cell| cell.point)
        .collect();
    let service_doors: BTreeSet<_> = doors.iter().map(|edge| (edge.a, edge.b)).collect();
    let divided: BTreeSet<_> = service_doors
        .iter()
        .copied()
        .chain(partitions.iter().map(|edge| (edge.a, edge.b)))
        .collect();
    let public = available
        .iter()
        .copied()
        .filter(|&point| {
            matches!(
                grade.cell(point),
                Some(
                    FloorCellKind::Door
                        | FloorCellKind::Room(
                            RoomKind::Circulation | RoomKind::Meeting | RoomKind::Retail
                        )
                )
            )
        })
        .collect();
    [&available, &public]
        .into_iter()
        .all(|rooms| preserves_components(grade, rooms, corridor, &service_doors, &divided))
}

fn preserves_components(
    grade: &FloorPlan,
    available: &BTreeSet<Point>,
    corridor: &BTreeSet<Point>,
    service_doors: &BTreeSet<EdgeKey>,
    divided: &BTreeSet<EdgeKey>,
) -> bool {
    let mut unchecked: BTreeSet<_> = available.difference(corridor).copied().collect();
    while let Some(&start) = unchecked.first() {
        let old = reachable(grade, start, available, service_doors);
        let expected: BTreeSet<_> = old.difference(corridor).copied().collect();
        if reachable(grade, start, available, divided) != expected {
            return false;
        }
        unchecked.retain(|point| !expected.contains(point));
    }
    true
}

fn reachable(
    grade: &FloorPlan,
    start: Point,
    available: &BTreeSet<Point>,
    barriers: &BTreeSet<EdgeKey>,
) -> BTreeSet<Point> {
    let mut reached = BTreeSet::from([start]);
    let mut pending = VecDeque::from([start]);
    while let Some(at) = pending.pop_front() {
        for side in SIDES {
            let next = shift(at, side, 1);
            if available.contains(&next)
                && !barriers.contains(&edge_key(at, next))
                && !matches!(
                    grade.edge_between(at, next).map(|e| e.kind),
                    Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)
                )
                && reached.insert(next)
            {
                pending.push_back(next);
            }
        }
    }
    reached
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blocked_lane_leaves_the_original_floor_intact() {
        let site = HotelSite {
            version: crate::regional::HOTEL_SERVICE_CORRIDOR_REGION_GENERATOR_VERSION - 1,
            entrance: Point::new(-86880, -171076),
            inward: Point::new(0, 1),
        };
        let mut plan = site.plan(42);
        let grade = &mut plan.resolved_storeys.as_deref_mut().unwrap().floors[0];
        grade.props.push(crate::PropSlot {
            point: site.world(Point::new(64, 30)),
            role: PropRole::Table,
            facing: 0,
        });
        let original = plan.clone();
        assert!(fit(site, &mut plan).is_none());
        assert_eq!(plan, original);
    }
}
