use std::collections::BTreeSet;

use crate::{Point, PropRole, storeys::FloorCellKind as Cell, storeys::FloorEdgeKind as Edge};

use super::{
    LivingDecor, LivingDecorKind as Kind, LivingDecorMount as Mount, LivingFinishTier as Tier,
    LivingRoomPlan, RoomFit, SIDES, composition, distance, step,
};
use crate::furnishing::{
    dressing::{DressingMount, RoomDressing},
    houseplants::Houseplant,
    kitchen::room::aperture,
    seating::SeatingGroup,
};

pub(super) fn fit(
    room: &RoomFit<'_>,
    plan: &LivingRoomPlan,
    cells: &BTreeSet<Point>,
    seats: &[SeatingGroup],
    plants: &[Houseplant],
    marks: &[RoomDressing],
) -> Vec<LivingDecor> {
    let draw = room.rank(plan.anchor, 0x32f9_4a1c);
    let wall_kind = match (plan.tier, draw % 3) {
        (Tier::Premium, 0 | 1) => Kind::Ledge,
        (_, 0) => Kind::Landscape,
        _ => Kind::Botanical,
    };
    let wall = wall_mount(room, plan, cells, plants, marks, wall_kind).or_else(|| {
        (wall_kind == Kind::Ledge)
            .then(|| wall_mount(room, plan, cells, plants, marks, Kind::Landscape))
            .flatten()
    });
    let clear = |point| {
        cells.contains(&point)
            && !plants.iter().any(|plant| plant.anchor == point)
            && !marks.iter().any(|mark| {
                mark.anchor == point && matches!(mark.mount, DressingMount::Furniture { .. })
            })
    };
    let surface = match room.composition_school {
        Some(school) => composition::fit(room, plan, school, draw, seats, clear),
        None => legacy_surface(room, plan, draw, seats, clear),
    };
    wall.into_iter().chain(surface).collect()
}

fn legacy_surface(
    room: &RoomFit<'_>,
    plan: &LivingRoomPlan,
    draw: u64,
    seats: &[SeatingGroup],
    clear: impl Fn(Point) -> bool,
) -> Option<LivingDecor> {
    let surface_kind = match (plan.tier, (draw >> 8) % 3) {
        (Tier::Serviceable, 0) => Some(Kind::ReadingSet),
        (Tier::Serviceable, _) => None,
        (Tier::Premium, 0 | 1) => Some(Kind::Bonsai),
        (_, 0) => Some(Kind::ReadingSet),
        _ => Some(Kind::Ceramics),
    };
    surface_kind.and_then(|kind| {
        let support = seats
            .iter()
            .filter_map(|seat| seat.side_table)
            .filter(|&point| clear(point))
            .filter_map(|point| {
                plan.contacts
                    .iter()
                    .find(|c| c.fixture.point == point && c.fixture.role == PropRole::Table)
            })
            .min_by_key(|c| (room.rank(c.fixture.point, 0x5edc_12a3), c.fixture.point))?
            .fixture;
        Some(LivingDecor {
            kind,
            mount: Mount::Surface {
                support,
                offset_mm: [-205, 120],
            },
        })
    })
}

fn wall_mount(
    room: &RoomFit<'_>,
    plan: &LivingRoomPlan,
    cells: &BTreeSet<Point>,
    plants: &[Houseplant],
    marks: &[RoomDressing],
    kind: Kind,
) -> Option<LivingDecor> {
    let is_ledge = kind == Kind::Ledge;
    let depth_conflict = |p| {
        plants.iter().any(|plant| plant.anchor == p)
            || room
                .floor
                .props
                .iter()
                .any(|slot| slot.point == p && slot.role != PropRole::Chair)
            || is_ledge && room.reserved.occupied.contains(&p)
    };
    let (inside, outward) = cells
        .iter()
        .copied()
        .filter(|&p| {
            distance(p, plan.threshold) >= 2
                && !room.reserved.protects_opening(p)
                && !depth_conflict(p)
        })
        .flat_map(|p| (0..4).map(move |side| (p, side)))
        .filter(|&(p, side)| {
            let wall = step(p, side);
            let solid = match room.floor.edge_between(p, wall).map(|e| e.kind) {
                Some(Edge::Wall) => true,
                Some(_) => false,
                None => room.floor.cell(wall) == Some(Cell::Wall),
            };
            solid
                && !aperture(
                    room.floor,
                    room.seed,
                    room.building,
                    p,
                    SIDES[usize::from(side)],
                )
                && !marks.iter().any(|mark| {
                    mark.mount == DressingMount::Wall && mark.anchor == p && mark.facing == side
                })
        })
        .min_by_key(|&(p, side)| (room.rank(p, 0x7347_a7d0 + u64::from(side)), p, side))?;
    Some(LivingDecor {
        kind,
        mount: Mount::Wall {
            inside,
            wall: step(inside, outward),
            facing: (outward + 2) % 4,
            height_mm: if is_ledge { 1450 } else { 1570 },
        },
    })
}
