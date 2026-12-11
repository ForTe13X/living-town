//! Narrow private plans inside a redistributed belt apartment or row home.

use super::{FLAT_LEFT, Flat, Frame};
use crate::{Point, PropRole, PropSlot, RoomKind, storeys::FloorCellKind};

pub(super) struct FlatLayout {
    frame: Frame,
    front: i32,
    long: bool,
    rooms: [Option<Room>; 6],
}

#[derive(Clone, Copy)]
struct Room {
    kind: RoomKind,
    left: i32,
    min_y: i32,
    width: i32,
    depth: i32,
}

impl FlatLayout {
    pub(super) fn new(frame: Frame, flat: Flat, variant: u8, level: u8) -> Self {
        let width = frame.width - FLAT_LEFT - 1;
        let depth = flat.back - flat.front;
        let long = depth >= 14;
        let rooms = if long {
            Self::gallery_rooms(width, depth, variant, level)
        } else {
            Self::compact_rooms(width, depth, variant)
        };
        Self {
            frame,
            front: flat.front,
            long,
            rooms,
        }
    }

    fn compact_rooms(width: i32, depth: i32, variant: u8) -> [Option<Room>; 6] {
        use RoomKind::{Bath, Kitchen, Living, Rest, Workshop};
        let hall = (depth / 2 + (variant & 1) as i32).clamp(2, depth - 3);
        let kitchen = if width >= 9 { 3 } else { 2 };
        let wet = if width >= 8 && variant & 2 == 0 { 3 } else { 2 };
        let bed = width - wet - 1;
        let rear = depth - hall - 1;
        let lounge = width - kitchen;
        let living = if lounge - hall * 3 >= 2 {
            hall * 3
        } else {
            lounge
        };
        let bedroom = if bed > rear * 3 { bed / 2 } else { bed };
        [
            Some(Room {
                kind: Living,
                left: 0,
                min_y: 0,
                width: living,
                depth: hall,
            }),
            Some(Room {
                kind: Kitchen,
                left: width - kitchen,
                min_y: 0,
                width: kitchen,
                depth: hall,
            }),
            Some(Room {
                kind: Rest,
                left: 0,
                min_y: hall + 1,
                width: bedroom,
                depth: rear,
            }),
            Some(Room {
                kind: Bath,
                left: bed + 1,
                min_y: hall + 1,
                width: wet,
                depth: rear,
            }),
            (living < lounge).then_some(Room {
                kind: Workshop,
                left: living,
                min_y: 0,
                width: lounge - living,
                depth: hall,
            }),
            (bedroom < bed).then_some(Room {
                kind: if variant & 4 == 0 { Rest } else { Workshop },
                left: bedroom + 1,
                min_y: hall + 1,
                width: bed - bedroom - 1,
                depth: rear,
            }),
        ]
    }

    fn gallery_rooms(width: i32, depth: i32, variant: u8, level: u8) -> [Option<Room>; 6] {
        use RoomKind::{Bath, Kitchen, Living, Rest, Workshop};
        let count = if depth >= 18 { 5 } else { 4 };
        let mut roles = [
            (Living, 3),
            (Kitchen, 3),
            (Bath, 2),
            (Rest, 3),
            (Workshop, 3),
        ];
        if variant.wrapping_add(level) & 1 != 0 {
            roles.swap(0, 1);
        }
        let interior_depth = depth - (count - 1) as i32;
        let used: i32 = roles[..count].iter().map(|&(_, cells)| cells).sum();
        for n in 0..(interior_depth - used) as usize {
            let order = [0, 3, 1, count - 1];
            roles[order[n % order.len()]].1 += 1;
        }
        let mut y = 0;
        std::array::from_fn(|idx| {
            if idx >= count {
                return None;
            }
            let (kind, depth) = roles[idx];
            let room = Room {
                kind,
                left: 2,
                min_y: y,
                width: width - 2,
                depth,
            };
            y += depth + 1;
            Some(room)
        })
    }

    pub(super) fn cell(&self, local: Point) -> FloorCellKind {
        use FloorCellKind::{Door, Room as Floor, Wall};
        let p = Point::new(local.x - FLAT_LEFT, local.y - self.front);
        if self.long && p.x == 0 {
            return Floor(RoomKind::Circulation);
        }
        for room in self.rooms.into_iter().flatten() {
            if self.long {
                if p == Point::new(1, room.min_y + (room.depth - 1) / 2) {
                    return Door;
                }
            } else if room.min_y > 0
                && p == Point::new(room.left + (room.width - 1) / 2, room.min_y - 1)
            {
                return Door;
            }
            if (room.left..room.left + room.width).contains(&p.x)
                && (room.min_y..room.min_y + room.depth).contains(&p.y)
            {
                return Floor(room.kind);
            }
        }
        Wall
    }

    pub(super) fn fixtures(self) -> impl Iterator<Item = PropSlot> {
        self.rooms.into_iter().flatten().flat_map(move |room| {
            use PropRole::{Chair, Cot, Counter, Shelf, Table};
            let [a, b] = match room.kind {
                RoomKind::Living | RoomKind::Workshop => [Table, Chair],
                RoomKind::Kitchen => [Counter, Shelf],
                RoomKind::Bath => [Chair, Counter],
                _ => [Cot, Shelf],
            };
            let right = room.left + room.width - 1;
            let back = room.min_y + room.depth - 1;
            let (at_a, at_b) = if matches!(room.kind, RoomKind::Living | RoomKind::Workshop)
                && (room.width > 2 || (!self.long && room.min_y == 0))
            {
                (
                    Point::new(right, room.min_y),
                    Point::new(room.left, room.min_y),
                )
            } else if matches!(room.kind, RoomKind::Kitchen) || room.width == 2 {
                (Point::new(right, back), Point::new(right, room.min_y))
            } else {
                (Point::new(right, back), Point::new(room.left, back))
            };
            [(a, at_a), (b, at_b)].map(|(role, offset)| {
                self.frame.fixture(
                    Point::new(FLAT_LEFT + offset.x, self.front + offset.y),
                    role,
                )
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, VecDeque};

    use super::*;

    #[test]
    fn narrow_fixtures_leave_all_combined_and_private_rooms_reachable() {
        for width in 5..=17 {
            for depth in 5..=26 {
                for variant in 0..8 {
                    for level in 0..=1 {
                        let frame = Frame {
                            corner: Point::new(0, 0),
                            cross: 1,
                            inward: 1,
                            transposed: false,
                            width: width + FLAT_LEFT + 1,
                            depth,
                        };
                        let flat = Flat {
                            front: 0,
                            back: depth,
                        };
                        let plan = || FlatLayout::new(frame, flat, variant, level);
                        let geometry = plan();
                        let fixtures: Vec<_> =
                            plan().fixtures().map(|fixture| fixture.point).collect();
                        let blocked: BTreeSet<_> = fixtures.iter().copied().collect();
                        assert_eq!(fixtures.len(), blocked.len());
                        let can_step = |point: Point| {
                            (FLAT_LEFT..FLAT_LEFT + width).contains(&point.x)
                                && (0..depth).contains(&point.y)
                                && geometry.cell(point).walkable()
                                && !blocked.contains(&point)
                        };
                        let start = Point::new(FLAT_LEFT, 1);
                        assert!(can_step(start));
                        let mut visited = BTreeSet::from([start]);
                        let mut queue = VecDeque::from([start]);
                        while let Some(p) = queue.pop_front() {
                            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                                let next = Point::new(p.x + dx, p.y + dy);
                                if can_step(next) && visited.insert(next) {
                                    queue.push_back(next);
                                }
                            }
                        }
                        for y in 0..depth {
                            for x in FLAT_LEFT..FLAT_LEFT + width {
                                let p = Point::new(x, y);
                                assert_eq!(
                                    visited.contains(&p),
                                    can_step(p),
                                    "{width}x{depth}, {variant}, {level}, {p:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
