//! Service landings in existing back-of-house circulation.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{SupplyFamily, kitchen::room::Reservations};
use crate::{
    BuildingPlan, Point, PropSlot, RoomKind,
    regional::{RegionalWorld, SERVICE_LANDING_REGION_GENERATOR_VERSION},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceLandingKind {
    MedicalReceiving,
    HotelService,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServiceLanding {
    pub kind: ServiceLandingKind,
    pub door: Point,
    pub outside: Point,
    /// First walkable indoor contact beyond the threshold.
    pub inside: Point,
    pub inward: [i32; 2],
    /// Two adjacent cells beyond the immediate door swing, axial first.
    /// Both cells have a full clear step inland.
    pub landing: [Point; 2],
    pub fixture: PropSlot,
    pub working: Point,
    /// Cardinal traversal from the outside contact through the axial landing
    /// to the existing working side. The fixture itself remains occupied.
    pub route: Vec<Point>,
}

impl RegionalWorld {
    pub fn service_landing(&self, building: Point) -> Option<&ServiceLanding> {
        if self.version() < SERVICE_LANDING_REGION_GENERATOR_VERSION {
            return None;
        }
        let fit = if let Some(campus) = self
            .medical_campuses()
            .iter()
            .find(|c| c.entrance == building)
        {
            campus.service_landing(|point| {
                self.clinical_reserve(StoreyPosition { point, level: 0 })
                    == Some(SupplyFamily::Medical)
            })
        } else {
            self.hotel_buildings()
                .iter()
                .find(|hotel| hotel.site.entrance == building)?
                .service_landing()
        }?;
        (self.tile(fit.outside).walkable() && !self.ground_detail_blocks_at(fit.outside))
            .then_some(fit)
    }
}

const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

fn step(at: Point, [dx, dy]: [i32; 2]) -> Point {
    Point::new(at.x + dx, at.y + dy)
}

fn passable(floor: &FloorPlan, from: Point, to: Point) -> bool {
    !matches!(
        floor.edge_between(from, to).map(|edge| edge.kind),
        Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)
    )
}

pub(crate) fn fit(
    plan: &BuildingPlan,
    kind: ServiceLandingKind,
    door: Point,
    outside: Point,
    accepts_fixture: impl Fn(PropSlot) -> bool,
) -> Option<ServiceLanding> {
    let storeys = plan.resolved_storeys.as_deref()?;
    let floor = storeys.floor(0)?;
    let inward = [door.x - outside.x, door.y - outside.y];
    if door == plan.door || floor.cell(outside).is_some() || !SIDES.contains(&inward) {
        return None;
    }
    match floor.edge_between(outside, door).map(|edge| edge.kind) {
        Some(FloorEdgeKind::Door { anchor }) if anchor == door => (),
        None if floor.cell(door) == Some(FloorCellKind::Door) => (),
        _ => return None,
    }

    let reserves = Reservations::new(plan, storeys, floor);
    let stair_cells: BTreeSet<_> = storeys
        .stairs
        .iter()
        .filter(|flight| flight.lower.level == 0 || flight.upper.level == 0)
        .flat_map(|flight| {
            [flight.lower.point, flight.upper.point]
                .into_iter()
                .chain(flight.treads)
        })
        .collect();
    let clear = |point| {
        matches!(
            (kind, floor.cell(point)),
            (
                ServiceLandingKind::MedicalReceiving,
                Some(FloorCellKind::Room(RoomKind::Storage))
            ) | (
                ServiceLandingKind::HotelService,
                Some(FloorCellKind::Room(
                    RoomKind::Circulation | RoomKind::Kitchen
                ))
            )
        ) && !reserves.occupied.contains(&point)
            && !stair_cells.contains(&point)
    };
    let inside = step(door, inward);
    let axial = step(inside, inward);
    if !clear(inside) || !passable(floor, door, inside) || !passable(floor, inside, axial) {
        return None;
    }

    let quiet = |point| clear(point) && !reserves.protects_body(point);
    let [dx, dy] = inward;
    let lateral = [[-dy, dx], [dy, -dx]].into_iter().find_map(|side| {
        let wing = step(axial, side);
        let before = step(inside, side);
        let ahead = step(axial, inward);
        let wing_ahead = step(wing, inward);
        ([axial, wing, ahead, wing_ahead].into_iter().all(quiet)
            && clear(before)
            && [
                (inside, before),
                (before, wing),
                (axial, wing),
                (axial, ahead),
                (wing, wing_ahead),
                (ahead, wing_ahead),
            ]
            .into_iter()
            .all(|(a, b)| floor.edge_between(a, b).is_none()))
        .then_some(wing)
    })?;

    // Keep separate edges for the door throat and the two-cell landing. The
    // destination search starts beyond the door and stays in service rooms.
    let mut came_from = BTreeMap::from([(axial, (0u32, axial))]);
    let mut queue = VecDeque::from([axial]);
    while let Some(from) = queue.pop_front() {
        let length = came_from[&from].0 + 1;
        for to in SIDES.map(|side| step(from, side)) {
            if clear(to)
                && to != door
                && to != inside
                && passable(floor, from, to)
                && let std::collections::btree_map::Entry::Vacant(entry) = came_from.entry(to)
            {
                entry.insert((length, from));
                queue.push_back(to);
            }
        }
    }

    let (fixture, working) = floor
        .props
        .iter()
        .copied()
        .filter(|&slot| accepts_fixture(slot))
        .filter_map(|slot| {
            let working = step(slot.point, *SIDES.get(usize::from(slot.facing))?);
            let &(length, _) = came_from.get(&working)?;
            (floor.cell(slot.point) == floor.cell(working)
                && floor.edge_between(slot.point, working).is_none()
                && ![inside, axial, lateral].contains(&working))
            .then_some((length, slot.point, slot, working))
        })
        .min_by_key(|&(length, point, ..)| (length, point))
        .map(|(_, _, slot, working)| (slot, working))?;

    let mut route = vec![working];
    let mut cur = working;
    while cur != axial {
        let &(_, prev) = came_from.get(&cur)?;
        route.push(prev);
        cur = prev;
    }
    route.extend([inside, door, outside]);
    route.reverse();
    Some(ServiceLanding {
        kind,
        door,
        outside,
        inside,
        inward,
        landing: [axial, lateral],
        fixture,
        working,
        route,
    })
}
