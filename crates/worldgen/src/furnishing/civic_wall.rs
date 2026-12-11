//! Fit shallow civic displays to partition faces in the resolved room plan.

use std::{cmp::Reverse, collections::BTreeSet};

use crate::{
    Point, RoomKind,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

use super::wall_groups::WallPlane;

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WallBay {
    /// Room-side support cell at the beginning of the run.
    pub room_cell: Point,
    /// Wall tile or the cell across a signed opaque edge, beside `room_cell`.
    pub wall_cell: Point,
    /// Room-side support cell at the end, equal to `room_cell` for a single bay.
    pub end_room_cell: Point,
    pub span_cells: u8,
}

/// Choose a one- or two-metre supporting run in the focal point's room component.
/// The display uses the wall plane and adds no occupied floor cells.
pub fn fit(floor: &FloorPlan, room: RoomKind, focal: Point) -> Option<WallBay> {
    fit_with(floor, room, focal, |_, _| true)
}

/// Fit a wall run while reserving bays occupied by other wall equipment.
pub fn fit_with(
    floor: &FloorPlan,
    room: RoomKind,
    focal: Point,
    permits: impl Fn(Point, Point) -> bool,
) -> Option<WallBay> {
    if floor.cell(focal) != Some(FloorCellKind::Room(room)) {
        return None;
    }

    let region = floor.room_region(focal, |_| true);
    if region.len() < 6 {
        return None;
    }
    let mut best = None;
    for &room_cell in &region {
        for normal @ (dx, dy) in SIDES {
            let tangent = (dy.abs(), dx.abs());
            if !permits(room_cell, step(room_cell, normal)) {
                continue;
            }
            let Some(plane) = support(floor, &region, room_cell, normal, tangent) else {
                continue;
            };
            let end = step(room_cell, tangent);
            let long = permits(end, step(end, normal))
                && floor.edge_between(room_cell, end).is_none()
                && support(floor, &region, end, normal, tangent) == Some(plane);
            let bay = WallBay {
                room_cell,
                wall_cell: step(room_cell, normal),
                end_room_cell: if long { end } else { room_cell },
                span_cells: if long { 2 } else { 1 },
            };
            let distance = |point: Point| point.x.abs_diff(focal.x) + point.y.abs_diff(focal.y);
            let rank = (
                Reverse(bay.span_cells),
                plane == WallPlane::Edge,
                distance(room_cell) + distance(bay.end_room_cell),
                room_cell,
                bay.wall_cell,
            );
            if best.is_none_or(|(old_rank, _)| rank < old_rank) {
                best = Some((rank, bay));
            }
        }
    }
    best.map(|(_, bay)| bay)
}

fn support(
    floor: &FloorPlan,
    region: &BTreeSet<Point>,
    point: Point,
    (dx, dy): (i32, i32),
    (tx, ty): (i32, i32),
) -> Option<WallPlane> {
    let inside = step(point, (-dx, -dy));
    let open_side = |a, b| region.contains(&b) && floor.edge_between(a, b).is_none();
    if !region.contains(&point)
        || !open_side(point, inside)
        || floor.props.iter().any(|slot| slot.point == point)
        || SIDES.into_iter().any(|direction| {
            let neighbor = step(point, direction);
            matches!(
                floor.cell(neighbor),
                Some(FloorCellKind::Door | FloorCellKind::Opening)
            ) || floor
                .edge_between(point, neighbor)
                .is_some_and(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
        })
    {
        return None;
    }

    // The facing area needs two connected lanes. This excludes the ends of
    // one-cell passages, even when they happen to contain an opaque wall.
    if [(tx, ty), (-tx, -ty)].into_iter().all(|tangent| {
        let side = step(point, tangent);
        let inside_side = step(inside, tangent);
        !open_side(point, side) || !open_side(side, inside_side) || !open_side(inside, inside_side)
    }) {
        return None;
    }

    let wall = step(point, (dx, dy));
    match floor.edge_between(point, wall).map(|edge| edge.kind) {
        Some(FloorEdgeKind::Wall) if matches!(floor.cell(wall), Some(FloorCellKind::Room(_))) => {
            Some(WallPlane::Edge)
        }
        None if floor.cell(wall) == Some(FloorCellKind::Wall)
            && matches!(
                floor.cell(step(wall, (dx, dy))),
                Some(FloorCellKind::Room(_))
            )
            && [(tx, ty), (-tx, -ty)]
                .into_iter()
                .all(|side| floor.cell(step(wall, side)).is_some()) =>
        {
            Some(WallPlane::Tile)
        }
        _ => None,
    }
}

fn step(point: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(point.x + dx, point.y + dy)
}
