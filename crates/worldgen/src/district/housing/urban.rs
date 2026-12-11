//! Compartmentalize a walk-up's private flats around the retained shared stair.

use std::collections::BTreeMap;

use super::{FLAT_LEFT, Flat, Frame, Stack};
use crate::{
    Point, PropRole, RoomKind, sample,
    storeys::{BuildingStoreys, DwellingPlan, FloorCellKind, StoreyPosition},
};

const PROGRAM: u64 = 0x435a_1e22_8ab3_70df;

pub(super) fn fit_interiors(
    seed: u64,
    frame: Frame,
    stack: Stack,
    structure: &mut BuildingStoreys,
    dwellings: &mut [DwellingPlan],
) {
    for floor in &mut structure.floors {
        let mut private = BTreeMap::new();
        floor.props.clear();
        for flat in stack.flats(floor.level as u8).into_iter().flatten() {
            let entry = frame.world(flat.entrance());
            let draw = sample(seed, PROGRAM, entry.x, entry.y);
            let layout = Interior::new(
                frame.width - FLAT_LEFT - 1,
                flat.back - flat.front,
                draw,
                floor.level,
            );
            let doorway = StoreyPosition {
                point: entry,
                level: floor.level,
            };
            let dwelling = dwellings
                .iter_mut()
                .find(|unit| unit.entrance == doorway)
                .expect("every fitted flat retains its entrance");
            dwelling.cells.clear();
            for (local, kind) in layout.cells() {
                let point = frame.world(flat_position(flat, local));
                assert!(
                    private.insert(point, kind).is_none(),
                    "private flats overlap"
                );
                if matches!(kind, FloorCellKind::Room(_)) {
                    dwelling.cells.push(point);
                }
            }
            dwelling.cells.sort_unstable();
            floor.props.extend(
                layout
                    .props
                    .into_iter()
                    .map(|(at, role)| frame.fixture(flat_position(flat, at), role)),
            );
        }
        for cell in &mut floor.cells {
            if let Some(kind) = private.remove(&cell.point) {
                cell.kind = kind;
            }
        }
        assert!(
            private.is_empty(),
            "private plans must fit a supported storey"
        );
    }
}

fn flat_position(flat: Flat, offset: Point) -> Point {
    Point::new(FLAT_LEFT + offset.x, flat.front + offset.y)
}

struct Interior {
    width: i32,
    cells: Vec<FloorCellKind>,
    props: Vec<(Point, PropRole)>,
}

#[derive(Clone, Copy)]
struct Bank {
    left: i32,
    door_row: i32,
    depth: i32,
    advance: i32,
}

impl Interior {
    fn new(width: i32, depth: i32, draw: u64, level: i8) -> Self {
        use RoomKind::*;
        let mut result = Self {
            width,
            cells: vec![FloorCellKind::Wall; (width * depth) as usize],
            props: Vec::new(),
        };
        let circulation = FloorCellKind::Room(Circulation);
        let variant = draw.wrapping_add(level as u64);
        if depth < 9 {
            for y in 0..=1 {
                for x in 0..width {
                    result.set(Point::new(x, y), circulation);
                }
            }
            let mut rooms = vec![(Bath, 2), (Rest, 4), (Kitchen, 4), (Living, 5)];
            result.fit_bank(
                Bank {
                    left: 0,
                    door_row: 2,
                    depth: depth - 3,
                    advance: 1,
                },
                &mut rooms,
                variant,
                Workshop,
            );
        } else {
            let gallery = ((depth - 1) / 2 + (variant % 3) as i32 - 1).clamp(4, depth - 5);
            for x in 0..width {
                result.set(Point::new(x, gallery), circulation);
            }
            for y in 1..gallery {
                result.set(Point::new(0, y), circulation);
            }
            let near = Bank {
                left: 2,
                door_row: gallery - 1,
                depth: gallery - 1,
                advance: -1,
            };
            let far = Bank {
                left: 0,
                door_row: gallery + 1,
                depth: depth - gallery - 2,
                advance: 1,
            };
            let (sleep, common) = if variant & 1 == 0 {
                (near, far)
            } else {
                (far, near)
            };
            let mut bedrooms = vec![(Rest, 4), (Bath, 2), (Rest, 4)];
            let mut living = vec![(Living, 6), (Kitchen, 4), (Living, 4)];
            result.fit_bank(sleep, &mut bedrooms, variant >> 1, Workshop);
            result.fit_bank(common, &mut living, variant >> 4, Service);
        }
        result
    }

    fn fit_bank(
        &mut self,
        bank: Bank,
        rooms: &mut Vec<(RoomKind, i32)>,
        draw: u64,
        extra: RoomKind,
    ) {
        let occupied = rooms.iter().map(|(_, width)| width + 1).sum::<i32>() - 1;
        let mut remainder = self.width - bank.left - occupied;
        while remainder >= 4 {
            let width = if remainder >= 8 { 3 } else { remainder - 1 };
            rooms.push((extra, width));
            remainder -= width + 1;
        }
        let widest = rooms
            .iter()
            .position(|&(kind, _)| kind == RoomKind::Living)
            .unwrap_or(0);
        rooms[widest].1 += remainder;
        let turn = (draw % rooms.len() as u64) as usize;
        rooms.rotate_left(turn);
        if draw & 8 != 0 {
            rooms.reverse();
        }
        let mut left = bank.left;
        for (index, &(role, width)) in rooms.iter().enumerate() {
            let access = if role == RoomKind::Living && (draw >> (index + 6)) & 1 == 0 {
                FloorCellKind::Room(RoomKind::Circulation)
            } else {
                FloorCellKind::Door
            };
            let mouth = left + (width - 1) / 2;
            self.set(Point::new(mouth, bank.door_row), access);
            self.fit_room(left, width, bank.door_row, bank.depth, bank.advance, role);
            left += width + 1;
        }
    }

    fn fit_room(
        &mut self,
        left: i32,
        width: i32,
        mut boundary: i32,
        mut depth: i32,
        advance: i32,
        mut role: RoomKind,
    ) {
        use RoomKind::*;
        while depth > 0 {
            let preferred = match role {
                Bath => 3,
                Rest | Storage | Service => 4,
                _ => 5,
            };
            let room_depth = if depth >= preferred + 3 {
                preferred
            } else {
                depth
            };
            for distance in 1..=room_depth {
                for x in left..left + width {
                    self.set(
                        Point::new(x, boundary + distance * advance),
                        FloorCellKind::Room(role),
                    );
                }
            }
            let near = boundary + advance;
            let far = boundary + room_depth * advance;
            self.furnish(role, left, width, near, far);
            depth -= room_depth;
            if depth > 0 {
                depth -= 1;
                boundary = far + advance;
                self.set(
                    Point::new(left + (width - 1) / 2, boundary),
                    FloorCellKind::Door,
                );
                role = match role {
                    Living => Workshop,
                    Kitchen => Living,
                    Bath => Service,
                    Rest | Workshop | Service => Storage,
                    Storage => Service,
                    _ => Storage,
                };
            }
        }
    }

    fn furnish(&mut self, kind: RoomKind, left: i32, width: i32, near: i32, far: i32) {
        use PropRole::*;
        let (first, second) = match kind {
            RoomKind::Bath => (Chair, Some(Counter)),
            RoomKind::Rest => (Cot, Some(Shelf)),
            RoomKind::Kitchen => (Counter, Some(Shelf)),
            RoomKind::Living | RoomKind::Workshop => (Table, Some(Chair)),
            RoomKind::Service => (Shelf, Some(Counter)),
            _ => (Shelf, None),
        };
        let right = left + width - 1;
        self.props.push((Point::new(right, far), first));
        if let Some(second) = second {
            let point = if width > 2 {
                Point::new(left, far)
            } else {
                Point::new(right, near)
            };
            self.props.push((point, second));
        }
    }

    fn set(&mut self, at: Point, kind: FloorCellKind) {
        self.cells[(at.y * self.width + at.x) as usize] = kind;
    }

    fn cells(&self) -> impl Iterator<Item = (Point, FloorCellKind)> + '_ {
        self.cells.iter().copied().enumerate().map(|(i, kind)| {
            let i = i as i32;
            (Point::new(i % self.width, i / self.width), kind)
        })
    }
}
