//! Lighting anchors on the resolved grade-level hotel architecture.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, RoomKind,
    hotel::HotelServiceCorridor,
    storeys::{BuildingStoreys, FloorCellKind, FloorEdgeKind, FloorPlan},
};

use super::public_waiting;

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const WALL_LIGHT_INTERVAL: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HotelLightKind {
    Reception,
    Waiting,
    Service,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HotelLight {
    pub tile: Point,
    /// Quarter turns from north. Public lights follow the furniture's face.
    /// Service lights face the wall that supports the fixture.
    pub facing: u8,
    pub kind: HotelLightKind,
}

/// Resolve grade lighting from the furnished lobby and the enclosed staff passage.
/// The presentation caller selects the generator version that enables these anchors.
pub fn public_lights(
    plan: &BuildingPlan,
    service: Option<&HotelServiceCorridor>,
) -> Vec<HotelLight> {
    if plan.kind != BuildingKind::Hotel {
        return Vec::new();
    }
    let Some(storeys) = plan.resolved_storeys.as_deref() else {
        return Vec::new();
    };
    let Some(grade) = storeys.floor(0) else {
        return Vec::new();
    };
    let reserved = reserved_tiles(grade, storeys);
    let mut lights = Vec::new();
    if let Some(upper) = storeys.floor(1) {
        lobby_lights(plan, grade, upper, &reserved, &mut lights);
    }
    if let Some(service) = service {
        corridor_lights(grade, service, &reserved, &mut lights);
    }
    lights
}

fn reserved_tiles(grade: &FloorPlan, storeys: &BuildingStoreys) -> BTreeSet<Point> {
    grade
        .edges
        .iter()
        .filter_map(|e| match e.kind {
            FloorEdgeKind::Door { anchor } => Some([anchor, e.a, e.b]),
            _ => None,
        })
        .flatten()
        .chain(
            storeys
                .stairs
                .iter()
                .filter(|s| s.lower.level == 0 || s.upper.level == 0)
                .flat_map(|s| [s.lower.point, s.upper.point].into_iter().chain(s.treads)),
        )
        .collect()
}

fn lobby_lights(
    plan: &BuildingPlan,
    grade: &FloorPlan,
    upper: &FloorPlan,
    reserved: &BTreeSet<Point>,
    lights: &mut Vec<HotelLight>,
) {
    let Some(waiting) = public_waiting(plan) else {
        return;
    };
    let Some(table) = waiting.coffee_table.filter(|s| grade.props.contains(s)) else {
        return;
    };
    let room = grade.room_region(table.point, |_| true);
    let supported = |p| {
        room.contains(&p)
            && !reserved.contains(&p)
            && upper.cell(p).is_some_and(FloorCellKind::walkable)
    };
    let anchors = [table.point]
        .into_iter()
        .chain(waiting.rug.iter().flat_map(|rug| rug.cells.iter().copied()));
    let waiting_tile = anchors
        .flat_map(|p| {
            [p].into_iter().chain(
                (0..4)
                    .map(move |facing| step(p, facing))
                    .filter(move |&q| grade.edge_between(p, q).is_none()),
            )
        })
        .filter(|&p| supported(p))
        .min_by_key(|&p| (distance(p, table.point), p));

    let occupied: BTreeSet<_> = grade.props.iter().map(|s| s.point).collect();
    let desks: BTreeMap<_, _> = grade
        .props
        .iter()
        .filter(|s| s.role == PropRole::Counter && s.facing < 4 && room.contains(&s.point))
        .map(|s| (s.point, s.facing))
        .collect();
    let mut candidates = Vec::new();
    for (&tile, &facing) in &desks {
        let visitor = step(tile, facing);
        let staff = step(tile, facing + 2);
        let shares_run = [facing + 1, facing + 3].into_iter().any(|d| {
            let neighbor = step(tile, d);
            desks.get(&neighbor) == Some(&facing) && grade.edge_between(tile, neighbor).is_none()
        });
        if supported(tile)
            && shares_run
            && distance(visitor, table.point) <= 10
            && waiting_tile.is_none_or(|waiting| distance(waiting, tile) >= 2)
            && [visitor, staff].into_iter().all(|p| {
                room.contains(&p) && !occupied.contains(&p) && grade.edge_between(tile, p).is_none()
            })
        {
            candidates.push((distance(visitor, table.point), tile, facing));
        }
    }
    candidates.sort_unstable();
    if let Some((_, tile, facing)) = candidates.first().copied() {
        lights.push(HotelLight {
            tile,
            facing,
            kind: HotelLightKind::Reception,
        });
        if let Some((_, far, facing)) = candidates
            .into_iter()
            .find(|&(_, p, _)| distance(p, tile) >= 4)
        {
            lights.push(HotelLight {
                tile: far,
                facing,
                kind: HotelLightKind::Reception,
            });
        }
    }
    if let Some(tile) = waiting_tile {
        lights.push(HotelLight {
            tile,
            facing: waiting.facing,
            kind: HotelLightKind::Waiting,
        });
    }
}

fn corridor_lights(
    grade: &FloorPlan,
    service: &HotelServiceCorridor,
    reserved: &BTreeSet<Point>,
    lights: &mut Vec<HotelLight>,
) {
    let room = Some(FloorCellKind::Room(RoomKind::Circulation));
    let rows = service
        .rows
        .iter()
        .skip(1)
        .take(service.rows.len().saturating_sub(2));
    for (i, &row) in rows.step_by(WALL_LIGHT_INTERVAL).enumerate() {
        if row.into_iter().any(|p| grade.cell(p) != room)
            || grade.edge_between(row[0], row[1]).is_some()
        {
            continue;
        }
        let preferred = i % 2;
        for side in [preferred, 1 - preferred] {
            let tile = row[side];
            let other = row[1 - side];
            let Some(facing) = (0..4).find(|&d| step(other, d) == tile) else {
                continue;
            };
            if !reserved.contains(&tile)
                && !lights.iter().any(|light| light.tile == tile)
                && grade
                    .edge_between(tile, step(tile, facing))
                    .is_some_and(|edge| edge.kind == FloorEdgeKind::Wall)
            {
                lights.push(HotelLight {
                    tile,
                    facing,
                    kind: HotelLightKind::Service,
                });
                break;
            }
        }
    }
}

fn step(point: Point, facing: u8) -> Point {
    let (dx, dy) = DIRECTIONS[usize::from(facing % 4)];
    Point::new(point.x + dx, point.y + dy)
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
